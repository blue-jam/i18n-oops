use axum::http::{HeaderMap, header};

use crate::App;

#[derive(Clone)]
pub struct Identity {
    pub uid: String,
    pub auth_time: u64,
    pub token: String,
}

pub async fn authenticate(app: &App, headers: &HeaderMap) -> Option<Identity> {
    let token = headers
        .get(header::AUTHORIZATION)?
        .to_str()
        .ok()?
        .strip_prefix("Bearer ")?;
    let (uid, auth_time) = app.auth.uid(token).await?;
    Some(Identity {
        uid,
        auth_time,
        token: token.to_owned(),
    })
}
