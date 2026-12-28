//! Registration and profiles: the production code and its database calls. The specification is in
//! `accounts_spec.rs`.

// Verus reads explicit early returns and nested `if let`, not every `?` or let chain.
#![allow(clippy::question_mark, clippy::collapsible_if)]

use vstd::prelude::*;

#[cfg(verus_only)]
use crate::accounts_spec::{
    account_contract, optional_view, profile_contract, register_contract, update_profile_contract,
    user_id_taken,
};
use crate::api_policy::{self, AccountStatus, RestrictedOperation};
#[cfg(verus_only)]
use crate::db::world;
use crate::db::{ApiError, ApiTx, begin, commit, log_failure, read_role, require_locked_role};
use crate::input::{self, short_text};
use crate::models::Profile;
#[cfg(verus_only)]
use crate::models::{profile_name, profile_user_id};
#[allow(unused_imports)] // Named only in contracts.
use crate::state::ProfileRow;
#[cfg(verus_only)]
#[allow(unused_imports)] // Named only in contracts.
use crate::state::has_role;
use crate::{sql, store::accounts as store};

verus! {

pub struct Account {
    pub status: AccountStatus,
    pub profile: Option<Profile>,
    pub default_language: Option<String>,
}

pub async fn account(db: &mut ApiTx, actor: Option<&str>) -> (result: Result<Option<Account>, ApiError>)
    ensures
        world(final(db)) == world(old(db)),
        account_contract(world(old(db)).db, match actor { Some(uid) => Some(uid@), None => None }, result),
{
    proof {
        reveal_strlit("member");
        reveal_strlit("admin");
    }
    let Some(uid) = actor else {
        return Ok(None);
    };
    let role = match read_role(db, uid).await {
        Ok(role) => role,
        Err(error) => return Err(error),
    };
    let status = match &role {
        Some(row) => api_policy::account_status(Some(row.0.as_str()), row.1, false),
        None => match read_withdrawal(db, uid).await {
            Ok(withdrawn) => api_policy::account_status(None, false, withdrawn),
            Err(error) => return Err(error),
        },
    };
    let (profile, default_language) = if matches!(status, AccountStatus::Member) {
        match profile_settings(db, uid).await {
            Ok((profile, language)) => (Some(profile), language),
            Err(error) => return Err(error),
        }
    } else {
        (None, None)
    };
    Ok(Some(Account { status, profile, default_language }))
}

pub async fn profile(db: &mut ApiTx, user_id: &str) -> (result: Result<Option<Profile>, ApiError>)
    ensures
        world(final(db)) == world(old(db)),
        profile_contract(world(old(db)).db, user_id@, result),
{
    let Some(normalized) = api_policy::normalize_user_id(input::bytes(user_id)) else {
        return Ok(None);
    };
    let Some(normalized) = input::utf8(normalized) else {
        return Ok(None);
    };
    public_profile(db, normalized.as_str()).await
}

pub async fn register(db: &mut ApiTx, actor: &str, user_id: &str, display_name: &str) -> (result: Result<Profile, ApiError>)
    ensures
        register_contract(world(old(db)).db, world(final(db)).db, actor@, user_id@, display_name@, result),
{
    proof {
        reveal_strlit("member");
    }
    let name = input::trimmed(display_name);
    let Some(id) = api_policy::registration_user_id(input::bytes(input::trimmed(user_id))) else {
        return Err(ApiError::InvalidUserId);
    };
    let Some(id) = input::utf8(id) else {
        return Err(ApiError::InvalidUserId);
    };
    if !short_text(name, 50, 512) || !input::is_plain(name) {
        return Err(ApiError::InvalidDisplayName);
    }
    if let Err(error) = begin(db).await {
        return Err(error);
    }
    if let Err(error) = lock_account(db, actor).await {
        return Err(error);
    }
    let (has_identity, has_withdrawal) = match registration_state(db, actor).await {
        Ok(state) => state,
        Err(error) => return Err(error),
    };
    if !api_policy::can_register(has_identity, has_withdrawal) {
        return Err(ApiError::Forbidden);
    }
    match insert_member(db, actor).await {
        Ok(true) => {}
        Ok(false) => return Err(ApiError::Forbidden),
        Err(error) => return Err(error),
    }
    let profile = match insert_profile(db, actor, id.as_str(), name).await {
        Ok(Some(profile)) => profile,
        Ok(None) => return Err(ApiError::UserIdTaken),
        Err(error) => return Err(error),
    };
    if let Err(error) = commit(db, "register").await {
        return Err(error);
    }
    Ok(profile)
}

pub async fn update_profile(db: &mut ApiTx, actor: &str, display_name: &str, default_language: Option<&str>) -> (result: Result<Profile, ApiError>)
    ensures
        update_profile_contract(world(old(db)).db, world(final(db)).db, actor@, display_name@, optional_view(default_language), result),
{
    let name = input::trimmed(display_name);
    if !short_text(name, 50, 512) || !input::is_plain(name) {
        return Err(ApiError::InvalidDisplayName);
    }
    if let Some(language) = default_language {
        if !api_policy::supported_language(language) {
            return Err(ApiError::InvalidLanguage);
        }
    }
    if let Err(error) = begin(db).await {
        return Err(error);
    }
    if let Err(error) = require_locked_role(db, actor, RestrictedOperation::UpdateProfile).await {
        return Err(error);
    }
    let profile = match write_profile(db, actor, name, default_language).await {
        Ok(profile) => profile,
        Err(error) => return Err(error),
    };
    if let Err(error) = commit(db, "update_profile").await {
        return Err(error);
    }
    Ok(profile)
}

// TRUSTED: reads whether a withdrawal record exists for the UID.
#[verifier::external_body]
async fn read_withdrawal(db: &mut ApiTx, uid: &str) -> (result: Result<bool, ApiError>)
    ensures
        world(final(db)) == world(old(db)),
        match result {
            Ok(found) => found == world(old(db)).db.withdrawals.contains(uid@),
            Err(error) => error == ApiError::Database,
        },
{
    let mut connection = db.pool.acquire().await.map_err(log_failure)?;
    let marker = sql::withdrawal_marker(&mut connection, uid).await.map_err(log_failure)?;
    Ok(marker.is_some())
}

// TRUSTED: reads the member's own profile row. A missing row is a database error.
#[verifier::external_body]
async fn profile_settings(db: &mut ApiTx, uid: &str) -> (result: Result<(Profile, Option<String>), ApiError>)
    ensures
        world(final(db)) == world(old(db)),
        match result {
            Ok((profile, language)) => world(old(db)).db.profiles.contains_key(uid@)
                && profile_user_id(&profile) == world(old(db)).db.profiles[uid@].user_id
                && profile_name(&profile) == world(old(db)).db.profiles[uid@].display_name,
            Err(error) => error == ApiError::Database,
        },
{
    let (user_id, display_name, language) =
        store::profile_settings(&db.pool, uid).await.map_err(log_failure)?;
    Ok((Profile { user_id, display_name }, language))
}

// TRUSTED: selects the profile whose user_id equals the argument.
#[verifier::external_body]
async fn public_profile(db: &mut ApiTx, user_id: &str) -> (result: Result<Option<Profile>, ApiError>)
    ensures
        world(final(db)) == world(old(db)),
        match result {
            Ok(Some(profile)) => profile_user_id(&profile) == user_id@
                && user_id_taken(world(old(db)).db, user_id@),
            Ok(None) => !user_id_taken(world(old(db)).db, user_id@),
            Err(error) => error == ApiError::Database,
        },
{
    store::public_profile(&db.pool, user_id).await.map_err(log_failure)
}

// TRUSTED: takes the advisory lock that registration and withdrawal of one UID share.
#[verifier::external_body]
async fn lock_account(db: &mut ApiTx, uid: &str) -> (result: Result<(), ApiError>)
    ensures
        world(final(db)) == world(old(db)),
        result matches Err(error) ==> error == ApiError::Database,
{
    sql::lock_account_changes(db.connection()?, uid).await.map_err(log_failure)
}

// TRUSTED: two EXISTS queries over the identity and withdrawal tables.
#[verifier::external_body]
async fn registration_state(db: &mut ApiTx, uid: &str) -> (result: Result<(bool, bool), ApiError>)
    ensures
        world(final(db)) == world(old(db)),
        match result {
            Ok((identity, withdrawal)) => identity == world(old(db)).pending.identities.contains_key(uid@)
                && withdrawal == world(old(db)).pending.withdrawals.contains(uid@),
            Err(error) => error == ApiError::Database,
        },
{
    store::registration_state(db.connection()?, uid).await.map_err(log_failure)
}

// TRUSTED: inserts an enabled member row unless the UID already has an identity.
#[verifier::external_body]
async fn insert_member(db: &mut ApiTx, uid: &str) -> (result: Result<bool, ApiError>)
    ensures
        world(final(db)).db == world(old(db)).db,
        match result {
            Ok(true) => !world(old(db)).pending.identities.contains_key(uid@)
                && world(final(db)).pending == (crate::state::Data {
                    identities: world(old(db)).pending.identities.insert(uid@, ("member"@, true)),
                    ..world(old(db)).pending
                }),
            Ok(false) => world(old(db)).pending.identities.contains_key(uid@),
            Err(error) => error == ApiError::Database,
        },
{
    store::insert_member(db.connection()?, uid).await.map_err(log_failure)
}

// TRUSTED: inserts the profile unless the unique user_id is taken.
#[verifier::external_body]
async fn insert_profile(db: &mut ApiTx, uid: &str, user_id: &str, name: &str) -> (result: Result<Option<Profile>, ApiError>)
    ensures
        world(final(db)).db == world(old(db)).db,
        match result {
            Ok(Some(_)) => !user_id_taken(world(old(db)).pending, user_id@)
                && world(final(db)).pending == (crate::state::Data {
                    profiles: world(old(db)).pending.profiles.insert(uid@, ProfileRow {
                        user_id: user_id@,
                        display_name: name@,
                        language: None,
                    }),
                    ..world(old(db)).pending
                }),
            Ok(None) => user_id_taken(world(old(db)).pending, user_id@),
            Err(error) => error == ApiError::Database,
        },
{
    store::insert_profile(db.connection()?, uid, user_id, name)
        .await
        .map_err(log_failure)
}

// TRUSTED: updates the display name and language of the UID's own profile. A missing row is a
// database error.
#[verifier::external_body]
async fn write_profile(db: &mut ApiTx, uid: &str, name: &str, language: Option<&str>) -> (result: Result<Profile, ApiError>)
    ensures
        world(final(db)).db == world(old(db)).db,
        match result {
            Ok(_) => world(old(db)).pending.profiles.contains_key(uid@)
                && world(final(db)).pending == crate::accounts_spec::profile_updated(
                    world(old(db)).pending,
                    uid@,
                    name@,
                    crate::accounts_spec::optional_view(language),
                ),
            Err(error) => error == ApiError::Database,
        },
{
    store::update_profile(db.connection()?, uid, name, language)
        .await
        .map_err(log_failure)
}

} // verus!
