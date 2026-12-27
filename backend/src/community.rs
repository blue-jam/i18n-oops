//! Tag requests and reactions: the production code and its database calls. The specification is in
//! `community_spec.rs`, and reactions are written by `react.rs`.

// Verus reads explicit early returns, not every use of `?`.
#![allow(clippy::question_mark)]

use sqlx::types::Uuid;
use vstd::prelude::*;

use crate::api_policy::{self, RestrictedOperation};
#[cfg(verus_only)]
use crate::community_spec::{
    open_request, open_requests_of, request_added, request_resolved, request_tag_contract,
    review_tag_contract, reviewed, tag_requests_contract,
};
#[cfg(verus_only)]
use crate::db::world;
use crate::db::{ApiError, ApiTx, begin, commit, log_failure, require_locked_role, require_role};
use crate::input::{self, short_text};
use crate::models::{Reaction, TagRequest};
use crate::moderation::add_tag;
#[cfg(verus_only)]
use crate::moderation_spec::tag_added;
#[allow(unused_imports)] // Named only in contracts.
use crate::state::{Data, TagRequestRow};
use crate::store::community as store;

/// Reaction counts are public, and the query alone decides what they are.
pub async fn reactions(
    db: &mut ApiTx,
    post: u128,
    actor: Option<&str>,
) -> Result<Vec<Reaction>, ApiError> {
    store::reactions(&db.pool, Uuid::from_u128(post), actor)
        .await
        .map_err(log_failure)
}

verus! {

pub enum TagDecision {
    Approve(String, String),
    Merge(u128),
    Reject(bool),
}

pub async fn request_tag(db: &mut ApiTx, actor: &str, name: &str, category: &str, reason: &str) -> (result: Result<bool, ApiError>)
    ensures
        request_tag_contract(world(old(db)).db, world(final(db)).db, actor@, name@, category@, reason@, result),
{
    proof {
        reveal_strlit("member");
        reveal_strlit("admin");
    }
    if let Err(error) = begin(db).await {
        return Err(error);
    }
    if let Err(error) = require_locked_role(db, actor, RestrictedOperation::RequestTag).await {
        return Err(error);
    }
    let (label, why) = (input::trimmed(name), input::trimmed(reason));
    if !short_text(label, 80, 256) || !short_text(why, 1000, 4096) {
        return Err(ApiError::InvalidTagRequest);
    }
    let open = match lock_open_tag_requests(db, actor).await {
        Ok(open) => open,
        Err(error) => return Err(error),
    };
    if !api_policy::can_submit_tag_request(open) {
        return Err(ApiError::TagRequestLimit);
    }
    if let Err(error) = submit_tag(db, actor, label, category, why).await {
        return Err(error);
    }
    assert(request_added(world(old(db)).db, world(db).pending, actor@, label@, category@, why@));
    if let Err(error) = commit(db, "request_tag").await {
        return Err(error);
    }
    Ok(true)
}

pub async fn tag_requests(db: &mut ApiTx, actor: &str) -> (result: Result<Vec<TagRequest>, ApiError>)
    ensures
        world(final(db)) == world(old(db)),
        tag_requests_contract(world(old(db)).db, actor@, result),
{
    proof {
        reveal_strlit("member");
        reveal_strlit("admin");
    }
    if let Err(error) = require_role(db, actor, RestrictedOperation::ReviewTags).await {
        return Err(error);
    }
    query_tag_requests(db).await
}

pub async fn review_tag(db: &mut ApiTx, actor: &str, id: u128, decision: TagDecision) -> (result: Result<bool, ApiError>)
    ensures
        review_tag_contract(world(old(db)).db, world(final(db)).db, actor@, id, decision, result),
{
    proof {
        reveal_strlit("member");
        reveal_strlit("admin");
    }
    if let Err(error) = begin(db).await {
        return Err(error);
    }
    if let Err(error) = require_locked_role(db, actor, RestrictedOperation::ReviewTags).await {
        return Err(error);
    }
    let category = match lock_tag_request(db, id).await {
        Ok(Some(category)) => category,
        Ok(None) => return Ok(false),
        Err(error) => return Err(error),
    };
    let ghost before = world(db).pending;
    let ghost mut added = before;
    let ghost mut new_tag: u128 = 0;
    let (resolution, tag): (&str, Option<u128>) = match &decision {
        TagDecision::Approve(name_ja, name_en) => {
            let (ja, en) = (input::trimmed(name_ja.as_str()), input::trimmed(name_en.as_str()));
            match add_tag(db, ja, en, category.as_str()).await {
                Ok((_, tag)) => {
                    proof {
                        added = world(db).pending;
                        new_tag = tag;
                    }
                    ("approved", Some(tag))
                }
                Err(error) => return Err(error),
            }
        }
        TagDecision::Merge(tag) => ("merged", Some(*tag)),
        TagDecision::Reject(true) => ("rejected", None),
        TagDecision::Reject(false) => return Err(ApiError::InvalidTagRequest),
    };
    match resolve_tag(db, id, resolution, tag).await {
        Ok(true) => {}
        Ok(false) => return Err(ApiError::InvalidTag),
        Err(error) => return Err(error),
    }
    let ghost staged = world(db).pending;
    proof {
        match &decision {
            TagDecision::Approve(ja, en) => {
                assert(tag_added(before, added, new_tag, crate::input::trim_of(ja@), crate::input::trim_of(en@), before.tag_requests[id].category));
                assert(staged == request_resolved(added, id, "approved"@, Some(new_tag)));
            }
            _ => {}
        }
        assert(reviewed(before, staged, id, decision));
    }
    if let Err(error) = commit(db, "review_tag").await {
        return Err(error);
    }
    Ok(true)
}

// TRUSTED: takes the member's request lock, then counts their open requests.
#[verifier::external_body]
async fn lock_open_tag_requests(db: &mut ApiTx, uid: &str) -> (result: Result<i64, ApiError>)
    ensures
        world(final(db)) == world(old(db)),
        match result {
            Ok(open) => open == open_requests_of(world(old(db)).pending, uid@).len(),
            Err(error) => error == ApiError::Database,
        },
{
    store::lock_open_tag_requests(db.connection()?, uid)
        .await
        .map_err(log_failure)
}

// TRUSTED: inserts one open request under a new ID.
#[verifier::external_body]
async fn submit_tag(db: &mut ApiTx, uid: &str, name: &str, category: &str, reason: &str) -> (result: Result<(), ApiError>)
    ensures
        world(final(db)).db == world(old(db)).db,
        match result {
            Ok(()) => request_added(world(old(db)).pending, world(final(db)).pending, uid@, name@, category@, reason@),
            Err(error) => error == ApiError::Database,
        },
{
    store::submit_tag(db.connection()?, uid, name, category, reason)
        .await
        .map_err(log_failure)
}

// TRUSTED: selects open requests.
#[verifier::external_body]
async fn query_tag_requests(db: &mut ApiTx) -> (result: Result<Vec<TagRequest>, ApiError>)
    ensures
        world(final(db)) == world(old(db)),
        result matches Err(error) ==> error == ApiError::Database,
{
    store::tag_requests(&db.pool).await.map_err(log_failure)
}

// TRUSTED: locks the request only while it is open and returns its category.
#[verifier::external_body]
async fn lock_tag_request(db: &mut ApiTx, id: u128) -> (result: Result<Option<String>, ApiError>)
    ensures
        world(final(db)) == world(old(db)),
        match result {
            Ok(Some(category)) => open_request(world(old(db)).pending, id)
                && world(old(db)).pending.tag_requests[id].category == category@,
            Ok(None) => !open_request(world(old(db)).pending, id),
            Err(error) => error == ApiError::Database,
        },
{
    store::lock_tag_request(db.connection()?, Uuid::from_u128(id))
        .await
        .map_err(log_failure)
}

// TRUSTED: resolves the locked request, unless it names a tag that does not exist.
#[verifier::external_body]
async fn resolve_tag(db: &mut ApiTx, id: u128, resolution: &str, tag: Option<u128>) -> (result: Result<bool, ApiError>)
    requires
        world(old(db)).pending.tag_requests.contains_key(id),
    ensures
        world(final(db)).db == world(old(db)).db,
        match result {
            Ok(changed) => {
                let before = world(old(db)).pending;
                &&& changed == (tag matches Some(tag) ==> before.tags.contains_key(tag))
                &&& world(final(db)).pending == if changed {
                    request_resolved(before, id, resolution@, tag)
                } else {
                    before
                }
            },
            Err(error) => error == ApiError::Database,
        },
{
    store::resolve_tag(
        db.connection()?,
        Uuid::from_u128(id),
        resolution,
        tag.map(Uuid::from_u128),
    )
    .await
    .map_err(log_failure)
}

} // verus!
