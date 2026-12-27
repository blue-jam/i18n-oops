use i18n_oops_api::withdraw::{self, WithdrawError, WithdrawWorld};
use sqlx::PgPool;

use crate::{
    App,
    api_policy::{self, AccountStatus, RestrictedOperation},
    identity::Identity,
    input::short_text,
    models::Profile,
    service_error::{Result, ServiceError, db_error},
    store::accounts as store,
    transaction::commit,
};

pub struct Account {
    pub status: AccountStatus,
    pub profile: Option<Profile>,
    pub default_language: Option<String>,
}

pub async fn account(pool: &PgPool, identity: Option<&Identity>) -> Result<Option<Account>> {
    let Some(identity) = identity else {
        return Ok(None);
    };
    let role = store::role(pool, &identity.uid).await.map_err(db_error)?;
    let withdrawn = if role.is_none() {
        let mut connection = pool.acquire().await.map_err(db_error)?;
        store::withdrawal_marker(&mut connection, &identity.uid)
            .await
            .map_err(db_error)?
            .is_some()
    } else {
        false
    };
    let (kind, enabled) = role.as_ref().map_or((None, false), |(kind, enabled)| {
        (Some(kind.as_str()), *enabled)
    });
    let status = api_policy::account_status(kind, enabled, withdrawn);
    let (profile, default_language) = if status == AccountStatus::Member {
        let (user_id, display_name, language) = store::profile_settings(pool, &identity.uid)
            .await
            .map_err(db_error)?;
        (
            Some(Profile {
                user_id,
                display_name,
            }),
            language,
        )
    } else {
        (None, None)
    };
    Ok(Some(Account {
        status,
        profile,
        default_language,
    }))
}

pub async fn profile(pool: &PgPool, user_id: &str) -> Result<Option<Profile>> {
    let Some(normalized) = api_policy::normalize_user_id(user_id.as_bytes())
        .and_then(|bytes| String::from_utf8(bytes).ok())
    else {
        return Ok(None);
    };
    store::public_profile(pool, &normalized)
        .await
        .map_err(db_error)
}

pub async fn register(
    pool: &PgPool,
    identity: &Identity,
    user_id: &str,
    display_name: &str,
) -> Result<Profile> {
    let display_name = display_name.trim();
    let Some(user_id) = api_policy::registration_user_id(user_id.trim().as_bytes())
        .and_then(|bytes| String::from_utf8(bytes).ok())
    else {
        return Err("invalid_user_id".into());
    };
    if !short_text(display_name, 50, 512) {
        return Err("invalid_display_name".into());
    }

    let mut tx = pool.begin().await.map_err(db_error)?;
    store::lock_account_changes(&mut tx, &identity.uid)
        .await
        .map_err(db_error)?;
    let (has_identity, has_withdrawal) = store::registration_state(&mut tx, &identity.uid)
        .await
        .map_err(db_error)?;
    if !api_policy::can_register(has_identity, has_withdrawal)
        || !store::insert_member(&mut tx, &identity.uid)
            .await
            .map_err(db_error)?
    {
        return Err("forbidden".into());
    }
    let profile = store::insert_profile(&mut tx, &identity.uid, &user_id, display_name)
        .await
        .map_err(db_error)?
        .ok_or("user_id_taken")?;
    commit(tx, "register").await?;
    Ok(profile)
}

pub async fn update_profile(
    pool: &PgPool,
    identity: &Identity,
    display_name: &str,
    default_language: Option<&str>,
) -> Result<Profile> {
    let display_name = display_name.trim();
    if !short_text(display_name, 50, 512) {
        return Err("invalid_display_name".into());
    }
    if default_language.is_some_and(|value| !api_policy::supported_language(value)) {
        return Err("invalid_language".into());
    }
    let mut tx = pool.begin().await.map_err(db_error)?;
    identity
        .lock_role(&mut tx, RestrictedOperation::UpdateProfile)
        .await?;
    let profile = store::update_profile(&mut tx, &identity.uid, display_name, default_language)
        .await
        .map_err(db_error)?;
    commit(tx, "update_profile").await?;
    Ok(profile)
}

pub async fn withdraw(app: &App, identity: &Identity) -> Result<bool> {
    let deletion = app.auth.clone().account_deletion(identity.token.clone());
    let mut world = WithdrawWorld::new(app.pool.clone(), deletion);
    withdraw::withdraw(&mut world, &identity.uid, identity.auth_time)
        .await
        .map_err(|error| {
            ServiceError(match error {
                WithdrawError::ReauthenticationRequired => "reauthentication_required",
                WithdrawError::Unavailable => "withdrawal_unavailable",
                WithdrawError::Forbidden => "forbidden",
                WithdrawError::FirebaseDeletionPending => "firebase_deletion_pending",
                WithdrawError::Database => "database_unavailable",
            })
        })
}
