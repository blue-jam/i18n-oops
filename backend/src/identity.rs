use axum::http::{HeaderMap, header};
use sqlx::{PgConnection, PgPool};

use crate::{
    App,
    api_policy::{self, RestrictedOperation},
    service_error::{Result, db_error},
    store::accounts,
};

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

impl Identity {
    pub async fn has_role(
        &self,
        pool: &PgPool,
        operation: RestrictedOperation,
    ) -> sqlx::Result<bool> {
        let required = api_policy::required_role(operation);
        Ok(accounts::role(pool, &self.uid)
            .await?
            .is_some_and(|(role, enabled)| api_policy::has_enabled_role(&role, enabled, required)))
    }

    pub async fn holds_locked_role(
        &self,
        tx: &mut PgConnection,
        operation: RestrictedOperation,
    ) -> sqlx::Result<bool> {
        let required = api_policy::required_role(operation);
        Ok(accounts::lock_role(tx, &self.uid, required)
            .await?
            .is_some_and(|(role, enabled)| api_policy::has_enabled_role(&role, enabled, required)))
    }

    pub async fn lock_role(
        &self,
        tx: &mut PgConnection,
        operation: RestrictedOperation,
    ) -> Result<()> {
        if self
            .holds_locked_role(tx, operation)
            .await
            .map_err(db_error)?
        {
            Ok(())
        } else {
            Err("forbidden".into())
        }
    }
}
