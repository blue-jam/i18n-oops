use std::{
    collections::HashMap,
    sync::Arc,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use futures_core::future::BoxFuture;
use jsonwebtoken::{Algorithm, DecodingKey, Validation, decode, decode_header};
use openssl::x509::X509;
use serde::Deserialize;
use tokio::sync::Mutex;

use crate::api_policy;

const CERTIFICATES: &str =
    "https://www.googleapis.com/robot/v1/metadata/x509/securetoken@system.gserviceaccount.com";

pub struct Auth {
    project: String,
    client: reqwest::Client,
    keys: Mutex<Option<KeyCache>>,
    web_api_key: String,
    #[cfg(debug_assertions)]
    pub test_tokens: Vec<(&'static str, String)>,
}

struct KeyCache {
    keys: HashMap<String, String>,
    expires: Instant,
}

#[derive(Deserialize)]
struct Claims {
    sub: String,
    iat: u64,
    auth_time: u64,
    firebase: FirebaseClaims,
}

#[derive(Deserialize)]
struct FirebaseClaims {
    sign_in_provider: String,
    tenant: Option<String>,
}

impl Auth {
    pub fn new(project: String, web_api_key: String) -> anyhow::Result<Self> {
        Ok(Self {
            project,
            web_api_key,
            client: reqwest::Client::builder()
                .timeout(Duration::from_secs(5))
                .redirect(reqwest::redirect::Policy::none())
                .build()?,
            keys: Mutex::new(None),
            #[cfg(debug_assertions)]
            test_tokens: Vec::new(),
        })
    }

    async fn certificate(&self, kid: &str) -> anyhow::Result<Option<String>> {
        let mut cache = self.keys.lock().await;
        if let Some(current) = cache
            .as_ref()
            .filter(|entry| entry.expires > Instant::now())
        {
            return Ok(current.keys.get(kid).cloned());
        }

        let response = self
            .client
            .get(CERTIFICATES)
            .send()
            .await?
            .error_for_status()?;
        let max_age = response
            .headers()
            .get("cache-control")
            .and_then(|value| value.to_str().ok())
            .and_then(|value| {
                value
                    .split(',')
                    .find_map(|item| item.trim().strip_prefix("max-age=")?.parse::<u64>().ok())
            })
            .unwrap_or(0);
        let age = response
            .headers()
            .get("age")
            .and_then(|value| value.to_str().ok())
            .and_then(|value| value.parse::<u64>().ok())
            .unwrap_or(0);
        let keys: HashMap<String, String> = response.json().await?;
        let selected = keys.get(kid).cloned();
        *cache = Some(KeyCache {
            keys,
            expires: Instant::now()
                + Duration::from_secs(api_policy::certificate_cache_ttl(max_age, age)),
        });
        Ok(selected)
    }

    pub async fn uid(&self, token: &str) -> Option<(String, u64)> {
        let now = Self::now()?;
        #[cfg(debug_assertions)]
        if let Some((uid, _)) = self.test_tokens.iter().find(|(_, secret)| {
            secret.len() == token.len() && openssl::memcmp::eq(secret.as_bytes(), token.as_bytes())
        }) {
            return Some(((*uid).into(), now));
        }

        if self.project.is_empty() {
            return None;
        }

        let header = decode_header(token).ok()?;
        if header.alg != Algorithm::RS256 {
            return None;
        }
        let cert = match self.certificate(header.kid.as_deref()?).await {
            Ok(cert) => cert?,
            Err(error) => {
                tracing::warn!(%error, "Firebase signing certificates unavailable");
                return None;
            }
        };
        let rsa = X509::from_pem(cert.as_bytes())
            .ok()?
            .public_key()
            .ok()?
            .rsa()
            .ok()?;
        let key = DecodingKey::from_rsa_raw_components(&rsa.n().to_vec(), &rsa.e().to_vec());
        let mut validation = Validation::new(Algorithm::RS256);
        validation.set_issuer(&[format!("https://securetoken.google.com/{}", self.project)]);
        validation.set_audience(&[&self.project]);
        validation.set_required_spec_claims(&["exp", "iss", "aud", "sub"]);
        validation.leeway = 0;
        let claims = decode::<Claims>(token, &key, &validation).ok()?.claims;
        if !api_policy::firebase_claims_allowed(
            claims.sub.len(),
            claims.sub.chars().count(),
            claims.sub.contains('\0'),
            now,
            claims.iat,
            claims.auth_time,
            &claims.firebase.sign_in_provider,
            claims.firebase.tenant.is_some(),
        ) {
            return None;
        }
        Some((claims.sub, claims.auth_time))
    }

    pub fn now() -> Option<u64> {
        Some(SystemTime::now().duration_since(UNIX_EPOCH).ok()?.as_secs())
    }

    /// The deletion of the token owner's account, or `None` when deletion isn't configured.
    pub fn account_deletion(self: Arc<Self>, token: String) -> Option<BoxFuture<'static, bool>> {
        if !self.deletion_available() {
            return None;
        }
        Some(Box::pin(async move { self.delete_user(&token).await }))
    }

    pub fn deletion_available(&self) -> bool {
        #[cfg(debug_assertions)]
        if !self.test_tokens.is_empty() {
            return true;
        }
        !self.web_api_key.is_empty()
    }

    /// Returns `true` once the account of the token's owner is gone.
    async fn delete_user(&self, token: &str) -> bool {
        #[cfg(debug_assertions)]
        if self.test_tokens.iter().any(|(_, secret)| secret == token) {
            return true;
        }
        if self.web_api_key.is_empty() {
            return false;
        }
        let result = self
            .client
            .post("https://identitytoolkit.googleapis.com/v1/accounts:delete")
            .query(&[("key", &self.web_api_key)])
            .json(&[("idToken", token)].into_iter().collect::<HashMap<_, _>>())
            .send()
            .await;
        let Ok(response) = result else { return false };
        if response.status().is_success() {
            return true;
        }
        #[derive(Deserialize)]
        struct ErrorBody {
            error: ErrorMessage,
        }
        #[derive(Deserialize)]
        struct ErrorMessage {
            message: String,
        }
        response
            .json::<ErrorBody>()
            .await
            .is_ok_and(|body| body.error.message == "USER_NOT_FOUND")
    }
}
