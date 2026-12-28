//! Translation requests and their results: the production code and its database calls. The
//! specification is in `translations_spec.rs`.

// Verus reads explicit early returns, not every use of `?`.
#![allow(clippy::question_mark)]

use sqlx::types::Uuid;
use vstd::prelude::*;

use crate::api_policy::{self, RestrictedOperation};
#[cfg(verus_only)]
use crate::db::world;
use crate::db::{
    ApiError, ApiTx, begin, commit, lock_public_post, log_failure, require_locked_role,
    require_role,
};
use crate::input;
use crate::models::{PendingTranslation, Translation};
use crate::posts::check_content;
#[allow(unused_imports)] // Named only in contracts.
use crate::state::Data;
#[cfg(verus_only)]
#[allow(unused_imports)] // Named only in contracts.
use crate::state::{member_pending_translations, translation, views};
use crate::store::translations as store;
#[cfg(verus_only)]
use crate::translations_spec::{
    already_requested, alts_match, finish_translation_contract, finished, has_status,
    pending_translations_contract, request_translation_contract, requested,
};

/// Published translations are public, and the query alone decides what they are.
pub async fn public(db: &mut ApiTx, post: u128) -> Result<Vec<Translation>, ApiError> {
    store::public(&db.pool, Uuid::from_u128(post))
        .await
        .map_err(log_failure)
}

verus! {

pub async fn pending(db: &mut ApiTx, actor: &str) -> (result: Result<Vec<PendingTranslation>, ApiError>)
    ensures
        world(final(db)) == world(old(db)),
        pending_translations_contract(world(old(db)).db, actor@, result),
{
    proof {
        reveal_strlit("member");
        reveal_strlit("admin");
    }
    if let Err(error) = require_role(db, actor, RestrictedOperation::ReviewTranslations).await {
        return Err(error);
    }
    query_pending(db).await
}

pub async fn request(db: &mut ApiTx, actor: &str, post: u128, language: &str) -> (result: Result<bool, ApiError>)
    ensures
        request_translation_contract(world(old(db)).db, world(final(db)).db, actor@, post, language@, result),
{
    proof {
        reveal_strlit("member");
        reveal_strlit("admin");
        reveal_strlit("pending");
        reveal_strlit("published");
    }
    if let Err(error) = begin(db).await {
        return Err(error);
    }
    if let Err(error) = require_locked_role(db, actor, RestrictedOperation::RequestTranslation).await {
        return Err(error);
    }
    if let Err(error) = lock_intake(db).await {
        return Err(error);
    }
    let original = match lock_public_post(db, post).await {
        Ok(Some(original)) => original,
        Ok(None) => return Ok(false),
        Err(error) => return Err(error),
    };
    if !api_policy::supported_language(language) || original.as_str() == language {
        return Err(ApiError::InvalidLanguage);
    }
    let status = match read_status(db, post, language).await {
        Ok(status) => status,
        Err(error) => return Err(error),
    };
    let state = match &status {
        Some(status) => api_policy::translation_state(Some(status.as_str())),
        None => api_policy::translation_state(None),
    };
    if !api_policy::translation_needs_intake(state) {
        return Ok(true);
    }
    let (daily_limit, used, pending_limit, pending, member_limit, member_pending) = match limits(db, actor).await {
        Ok(limits) => limits,
        Err(error) => return Err(error),
    };
    let Some(next) = api_policy::next_daily_count(used, daily_limit) else {
        return Err(ApiError::TranslationDailyLimit);
    };
    if !api_policy::translation_queue_has_room(member_pending, member_limit) {
        return Err(ApiError::TranslationMemberQueueFull);
    }
    if !api_policy::translation_queue_has_room(pending, pending_limit) {
        return Err(ApiError::TranslationQueueFull);
    }
    if let Err(error) = write_request(db, post, language, actor, next).await {
        return Err(error);
    }
    if let Err(error) = commit(db, "request").await {
        return Err(error);
    }
    Ok(true)
}

/// Publishes a pending translation, or records that it failed.
pub async fn finish(db: &mut ApiTx, actor: &str, post: u128, language: &str, text: Option<(String, Vec<String>, bool)>) -> (result: Result<bool, ApiError>)
    ensures
        finish_translation_contract(world(old(db)).db, world(final(db)).db, actor@, post, language@, text, result),
{
    proof {
        reveal_strlit("member");
        reveal_strlit("admin");
        reveal_strlit("pending");
    }
    if let Err(error) = begin(db).await {
        return Err(error);
    }
    if let Err(error) = require_locked_role(db, actor, RestrictedOperation::ReviewTranslations).await {
        return Err(error);
    }
    let visible = match lock_public_post(db, post).await {
        Ok(found) => found.is_some(),
        Err(error) => return Err(error),
    };
    let status = match read_status(db, post, language).await {
        Ok(status) => status,
        Err(error) => return Err(error),
    };
    let state = match &status {
        Some(status) => api_policy::translation_state(Some(status.as_str())),
        None => api_policy::translation_state(None),
    };
    if !api_policy::translation_can_finish(visible, state) {
        return Ok(false);
    }
    if let Some((body, alts, _)) = &text {
        if let Err(error) = check_content(body.as_str(), language, alts) {
            return Err(error);
        }
        let source = match source_alts(db, post).await {
            Ok(source) => source,
            Err(error) => return Err(error),
        };
        if !same_blank_alts(&source, alts) {
            return Err(ApiError::InvalidAlt);
        }
    }
    match write_result(db, post, language, &text).await {
        Ok(true) => {}
        Ok(false) => return Ok(false),
        Err(error) => return Err(error),
    }
    if let Err(error) = commit(db, "finish").await {
        return Err(error);
    }
    Ok(true)
}

fn same_blank_alts(source: &[String], translated: &[String]) -> (same: bool)
    ensures
        same == alts_match(views(source@), views(translated@)),
{
    if source.len() != translated.len() {
        return false;
    }
    let mut index: usize = 0;
    while index < source.len()
        invariant
            index <= source@.len() == translated@.len(),
            forall|i: int| 0 <= i < index ==> (crate::input::trim_of(#[trigger] views(source@)[i]).len() == 0)
                == (crate::input::trim_of(views(translated@)[i]).len() == 0),
        decreases source@.len() - index,
    {
        if input::is_blank(source[index].as_str()) != input::is_blank(translated[index].as_str()) {
            assert(views(source@)[index as int] == source@[index as int]@);
            assert(views(translated@)[index as int] == translated@[index as int]@);
            return false;
        }
        index += 1;
    }
    true
}

// TRUSTED: selects pending requests on public posts.
#[verifier::external_body]
async fn query_pending(db: &mut ApiTx) -> (result: Result<Vec<PendingTranslation>, ApiError>)
    ensures
        world(final(db)) == world(old(db)),
        result matches Err(error) ==> error == ApiError::Database,
{
    store::pending(&db.pool).await.map_err(log_failure)
}

// TRUSTED: takes the lock that serializes translation requests, so the limits stay true.
#[verifier::external_body]
async fn lock_intake(db: &mut ApiTx) -> (result: Result<(), ApiError>)
    ensures
        world(final(db)) == world(old(db)),
        result matches Err(error) ==> error == ApiError::Database,
{
    store::lock_intake(db.connection()?).await.map_err(log_failure)
}

// TRUSTED: reads the status of one language of one post.
#[verifier::external_body]
async fn read_status(db: &mut ApiTx, post: u128, language: &str) -> (result: Result<Option<String>, ApiError>)
    ensures
        world(final(db)) == world(old(db)),
        match result {
            Ok(Some(status)) => translation(world(old(db)).pending, post, language@) matches Some(row)
                && row.status == status@,
            Ok(None) => translation(world(old(db)).pending, post, language@) is None,
            Err(error) => error == ApiError::Database,
        },
{
    store::status(db.connection()?, Uuid::from_u128(post), language)
        .await
        .map_err(log_failure)
}

// TRUSTED: reads the limits, today's count of the member, and the pending requests on public posts
// in total and by the member.
#[verifier::external_body]
async fn limits(db: &mut ApiTx, uid: &str) -> (result: Result<(i32, i32, i64, i64, i64, i64), ApiError>)
    ensures
        world(final(db)) == world(old(db)),
        match result {
            Ok((daily_limit, used, pending_limit, pending, member_limit, member_pending)) => {
                let data = world(old(db)).pending;
                &&& daily_limit == data.daily_translation_limit
                &&& used == crate::state::daily_count(data.daily_translations, uid@)
                &&& pending_limit == data.pending_translation_limit
                &&& pending == data.pending_translations
                &&& member_limit == data.member_pending_translation_limit
                &&& member_pending == member_pending_translations(data, uid@)
            },
            Err(error) => error == ApiError::Database,
        },
{
    let (today, daily_limit, used, pending_limit, pending, member_limit, member_pending) =
        store::limits(db.connection()?, uid).await.map_err(log_failure)?;
    db.today = Some(today);
    Ok((daily_limit, used, pending_limit, pending, member_limit, member_pending))
}

// TRUSTED: stores today's count and makes a missing or failed language pending.
#[verifier::external_body]
async fn write_request(db: &mut ApiTx, post: u128, language: &str, uid: &str, count: i32) -> (result: Result<(), ApiError>)
    requires
        !already_requested(world(old(db)).pending, post, language@),
        count == crate::state::daily_count(world(old(db)).pending.daily_translations, uid@) + 1,
    ensures
        world(final(db)).db == world(old(db)).db,
        match result {
            Ok(()) => world(final(db)).pending == requested(world(old(db)).pending, uid@, post, language@),
            Err(error) => error == ApiError::Database,
        },
{
    let day = db.today.ok_or(ApiError::Database)?;
    store::request(db.connection()?, Uuid::from_u128(post), language, uid, day, count)
        .await
        .map_err(log_failure)
}

// TRUSTED: reads the alt texts of the post's images in order.
#[verifier::external_body]
async fn source_alts(db: &mut ApiTx, post: u128) -> (result: Result<Vec<String>, ApiError>)
    ensures
        world(final(db)) == world(old(db)),
        match result {
            Ok(alts) => world(old(db)).pending.alts.contains_key(post)
                && world(old(db)).pending.alts[post] == views(alts@),
            Err(error) => error == ApiError::Database,
        },
{
    store::source_alts(db.connection()?, Uuid::from_u128(post))
        .await
        .map_err(log_failure)
}

// TRUSTED: updates the language only while it is pending: published with the trimmed body, or
// failed.
#[verifier::external_body]
async fn write_result(db: &mut ApiTx, post: u128, language: &str, text: &Option<(String, Vec<String>, bool)>) -> (result: Result<bool, ApiError>)
    ensures
        world(final(db)).db == world(old(db)).db,
        match result {
            Ok(changed) => {
                let before = world(old(db)).pending;
                &&& changed == has_status(before, post, language@, "pending"@)
                &&& world(final(db)).pending == if changed {
                    finished(before, post, language@, *text)
                } else {
                    before
                }
            },
            Err(error) => error == ApiError::Database,
        },
{
    let content = text
        .as_ref()
        .map(|(body, alts, machine)| (body.trim(), alts.as_slice(), *machine));
    store::finish(db.connection()?, Uuid::from_u128(post), language, content)
        .await
        .map_err(log_failure)
}

} // verus!
