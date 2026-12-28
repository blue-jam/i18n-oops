//! Reports, moderation, basic tags and inquiries: the production code and its database calls. The
//! specification is in `moderation_spec.rs`.

// Verus reads explicit early returns, not every use of `?`.
#![allow(clippy::question_mark)]

use sqlx::types::Uuid;
use vstd::prelude::*;

use crate::api_policy::{self, RestrictedOperation, TagSaveDecision, TextMetrics};
#[cfg(verus_only)]
use crate::db::world;
use crate::db::{ApiError, ApiTx, begin, commit, log_failure, require_locked_role};
use crate::input::{self, short_text};
use crate::models::{Inquiry, Report, Tag, inquiry_reviewed, report_flags};
#[cfg(verus_only)]
use crate::models::{inquiry_reviewed_spec, report_hidden_spec, report_reviewed_spec};
#[cfg(verus_only)]
use crate::moderation_spec::{
    close_inquiry_contract, dismiss_report_contract, dismissed, has_tag_room, hidden_by,
    hide_post_contract, inquiries_contract, inquiry_added, inquiry_closed, name_taken,
    open_inquiry, open_report, report_post_contract, report_recorded, reports_contract,
    save_tag_contract, save_tag_effect, send_inquiry_contract, tag_added, tag_renamed,
    valid_tag_names,
};
#[allow(unused_imports)] // Named only in contracts.
use crate::state::{Data, InquiryRow, PostRow, ReportRow, TagRow};
use crate::store::moderation as store;

/// Basic tags are public, and the query alone decides what they are.
pub async fn tags(db: &mut ApiTx) -> Result<Vec<Tag>, ApiError> {
    store::tags(&db.pool).await.map_err(log_failure)
}

fn tag_error(error: sqlx::Error) -> ApiError {
    if error
        .as_database_error()
        .is_some_and(|error| error.is_unique_violation())
    {
        ApiError::TagExists
    } else {
        log_failure(error)
    }
}

verus! {

/// Begins a transaction and holds the administrator's role in it.
async fn begin_admin(db: &mut ApiTx, actor: &str, operation: RestrictedOperation) -> (result: Result<(), ApiError>)
    requires
        crate::db::api_policy_admin(operation),
    ensures
        world(final(db)).db == world(old(db)).db,
        match result {
            Ok(()) => world(final(db)).pending == world(old(db)).db
                && crate::state::is_admin(world(old(db)).db, actor@),
            Err(ApiError::Forbidden) => !crate::state::is_admin(world(old(db)).db, actor@),
            Err(error) => error == ApiError::Database,
        },
{
    if let Err(error) = begin(db).await {
        return Err(error);
    }
    require_locked_role(db, actor, operation).await
}

pub async fn reports(db: &mut ApiTx, actor: &str) -> (result: Result<Vec<Report>, ApiError>)
    ensures
        world(final(db)).db == world(old(db)).db,
        reports_contract(world(old(db)).db, actor@, result),
{
    if let Err(error) = begin_admin(db, actor, RestrictedOperation::ListReports).await {
        return Err(error);
    }
    let mut rows = match query_reports(db).await {
        Ok(rows) => rows,
        Err(error) => return Err(error),
    };
    let mut pending: Vec<Report> = Vec::new();
    while !rows.is_empty()
        invariant
            forall|i: int| 0 <= i < pending@.len()
                ==> !report_reviewed_spec(&#[trigger] pending@[i]) && !report_hidden_spec(&pending@[i]),
        decreases rows@.len(),
    {
        let report = rows.remove(0);
        let (reviewed, hidden) = report_flags(&report);
        if api_policy::pending_review(reviewed, hidden) {
            pending.push(report);
        }
    }
    if let Err(error) = commit(db, "reports").await {
        return Err(error);
    }
    Ok(pending)
}

pub async fn inquiries(db: &mut ApiTx, actor: &str) -> (result: Result<Vec<Inquiry>, ApiError>)
    ensures
        world(final(db)).db == world(old(db)).db,
        inquiries_contract(world(old(db)).db, actor@, result),
{
    if let Err(error) = begin_admin(db, actor, RestrictedOperation::ListInquiries).await {
        return Err(error);
    }
    let mut rows = match query_inquiries(db).await {
        Ok(rows) => rows,
        Err(error) => return Err(error),
    };
    let mut pending: Vec<Inquiry> = Vec::new();
    while !rows.is_empty()
        invariant
            forall|i: int| 0 <= i < pending@.len() ==> !inquiry_reviewed_spec(&#[trigger] pending@[i]),
        decreases rows@.len(),
    {
        let inquiry = rows.remove(0);
        if api_policy::pending_review(inquiry_reviewed(&inquiry), false) {
            pending.push(inquiry);
        }
    }
    if let Err(error) = commit(db, "inquiries").await {
        return Err(error);
    }
    Ok(pending)
}

pub async fn report_post(db: &mut ApiTx, actor: &str, post: u128, reason: &str) -> (result: Result<bool, ApiError>)
    ensures
        report_post_contract(world(old(db)).db, world(final(db)).db, actor@, post, reason@, result),
{
    proof {
        reveal_strlit("member");
        reveal_strlit("admin");
    }
    let text = input::trimmed(reason);
    if !short_text(text, 500, 4096) {
        return Err(ApiError::InvalidReport);
    }
    if let Err(error) = begin(db).await {
        return Err(error);
    }
    if let Err(error) = require_locked_role(db, actor, RestrictedOperation::ReportPost).await {
        return Err(error);
    }
    let hidden = match lock_visible_post(db, post).await {
        Ok(hidden) => hidden,
        Err(error) => return Err(error),
    };
    if !api_policy::can_moderate_visible_post(hidden) {
        return Ok(false);
    }
    let (reported, used, limit) = match report_usage(db, post, actor).await {
        Ok(usage) => usage,
        Err(error) => return Err(error),
    };
    if reported {
        return Ok(true);
    }
    let Some(next) = api_policy::next_daily_count(used, limit) else {
        return Err(ApiError::ReportDailyLimit);
    };
    if let Err(error) = record_report(db, post, actor, text, next).await {
        return Err(error);
    }
    if let Err(error) = commit(db, "report_post").await {
        return Err(error);
    }
    Ok(true)
}

pub async fn hide_post(db: &mut ApiTx, actor: &str, post: u128) -> (result: Result<bool, ApiError>)
    ensures
        hide_post_contract(world(old(db)).db, world(final(db)).db, actor@, post, result),
{
    if let Err(error) = begin_admin(db, actor, RestrictedOperation::HidePost).await {
        return Err(error);
    }
    let hidden = match lock_post_for_moderation(db, post).await {
        Ok(hidden) => hidden,
        Err(error) => return Err(error),
    };
    if !api_policy::can_moderate_visible_post(hidden) {
        return Ok(false);
    }
    match mark_hidden(db, post).await {
        Ok(true) => {}
        Ok(false) => return Ok(false),
        Err(error) => return Err(error),
    }
    if let Err(error) = log_action(db, actor, post, "hide").await {
        return Err(error);
    }
    if let Err(error) = close_post_reports(db, post).await {
        return Err(error);
    }
    assert(world(db).pending == hidden_by(world(old(db)).db, actor@, post));
    if let Err(error) = commit(db, "hide_post").await {
        return Err(error);
    }
    Ok(true)
}

pub async fn dismiss_report(db: &mut ApiTx, actor: &str, report: u128) -> (result: Result<bool, ApiError>)
    ensures
        dismiss_report_contract(world(old(db)).db, world(final(db)).db, actor@, report, result),
{
    if let Err(error) = begin_admin(db, actor, RestrictedOperation::DismissReport).await {
        return Err(error);
    }
    let reviewed = match lock_report(db, report).await {
        Ok(reviewed) => reviewed,
        Err(error) => return Err(error),
    };
    if !api_policy::can_complete_review(reviewed) {
        return Ok(false);
    }
    let post = match close_report(db, report).await {
        Ok(Some(post)) => post,
        Ok(None) => return Ok(false),
        Err(error) => return Err(error),
    };
    if let Err(error) = log_action(db, actor, post, "dismiss_report").await {
        return Err(error);
    }
    assert(world(db).pending == dismissed(world(old(db)).db, actor@, report));
    if let Err(error) = commit(db, "dismiss_report").await {
        return Err(error);
    }
    Ok(true)
}

pub async fn save_tag(db: &mut ApiTx, actor: &str, id: Option<u128>, name_ja: &str, name_en: &str) -> (result: Result<Tag, ApiError>)
    ensures
        save_tag_contract(world(old(db)).db, world(final(db)).db, actor@, id, name_ja@, name_en@, result),
{
    if let Err(error) = begin_admin(db, actor, RestrictedOperation::SaveTag).await {
        return Err(error);
    }
    let (ja, en) = (input::trimmed(name_ja), input::trimmed(name_en));
    let tag = match id {
        Some(tag_id) => {
            let (ja_metrics, en_metrics) = (input::text_metrics(ja, 256), input::text_metrics(en, 256));
            match api_policy::decide_tag_save(true, None, ja_metrics, en_metrics) {
                TagSaveDecision::Update => match update_tag(db, tag_id, ja, en).await {
                    Ok(Some(tag)) => tag,
                    Ok(None) => return Err(ApiError::InvalidTag),
                    Err(error) => return Err(error),
                },
                _ => return Err(ApiError::InvalidTag),
            }
        }
        None => match add_tag(db, ja, en, "issue").await {
            Ok((tag, _)) => tag,
            Err(error) => return Err(error),
        },
    };
    let ghost staged = world(db).pending;
    assert(save_tag_effect(world(old(db)).db, staged, id, ja@, en@));
    if let Err(error) = commit(db, "save_tag").await {
        return Err(error);
    }
    Ok(tag)
}

/// Adds one basic tag within the catalog limit, under the catalog lock. Shared by `save_tag` and
/// by the approval of a request.
pub(crate) async fn add_tag(db: &mut ApiTx, ja: &str, en: &str, category: &str) -> (result: Result<(Tag, u128), ApiError>)
    ensures
        world(final(db)).db == world(old(db)).db,
        match result {
            Ok((_, tag)) => valid_tag_names(ja@, en@) && has_tag_room(world(old(db)).pending)
                && !name_taken(world(old(db)).pending, ja@, en@, None)
                && tag_added(world(old(db)).pending, world(final(db)).pending, tag, ja@, en@, category@),
            Err(ApiError::InvalidTag) => !valid_tag_names(ja@, en@)
                && world(final(db)).pending == world(old(db)).pending,
            Err(ApiError::TagLimit) => !has_tag_room(world(old(db)).pending),
            Err(ApiError::TagExists) => name_taken(world(old(db)).pending, ja@, en@, None),
            Err(error) => error == ApiError::Database,
        },
{
    let (ja_metrics, en_metrics): (TextMetrics, TextMetrics) =
        (input::text_metrics(ja, 256), input::text_metrics(en, 256));
    if matches!(api_policy::decide_tag_save(false, Some(0), ja_metrics, en_metrics), TagSaveDecision::InvalidTag) {
        return Err(ApiError::InvalidTag);
    }
    let count = match lock_tag_catalog(db).await {
        Ok(count) => count,
        Err(error) => return Err(error),
    };
    match api_policy::decide_tag_save(false, Some(count), ja_metrics, en_metrics) {
        TagSaveDecision::Insert => insert_tag(db, ja, en, category).await,
        TagSaveDecision::TagLimit => Err(ApiError::TagLimit),
        _ => Err(ApiError::InvalidTag),
    }
}

/// Accepts one anonymous inquiry within the hourly limit.
pub async fn send_inquiry(db: &mut ApiTx, reply_to: &str, body: &str) -> (result: Result<bool, ApiError>)
    ensures
        send_inquiry_contract(world(old(db)).db, world(final(db)).db, reply_to@, body@, result),
{
    let (address, text) = (input::trimmed(reply_to), input::trimmed(body));
    let has_space = input::has_space_or_control(address);
    if !api_policy::valid_inquiry_address(input::bytes(address), has_space)
        || !short_text(text, 2000, 8192)
    {
        return Err(ApiError::InvalidInquiry);
    }
    if let Err(error) = begin(db).await {
        return Err(error);
    }
    let count = match lock_inquiry_intake(db).await {
        Ok(count) => count,
        Err(error) => return Err(error),
    };
    if !api_policy::can_accept_inquiry(count) {
        return Err(ApiError::InquiryLimit);
    }
    if let Err(error) = insert_inquiry(db, address, text).await {
        return Err(error);
    }
    assert(inquiry_added(world(old(db)).db, world(db).pending, address@, text@));
    if let Err(error) = commit(db, "send_inquiry").await {
        return Err(error);
    }
    Ok(true)
}

pub async fn close_inquiry(db: &mut ApiTx, actor: &str, id: u128) -> (result: Result<bool, ApiError>)
    ensures
        close_inquiry_contract(world(old(db)).db, world(final(db)).db, actor@, id, result),
{
    if let Err(error) = begin_admin(db, actor, RestrictedOperation::CloseInquiry).await {
        return Err(error);
    }
    let reviewed = match lock_inquiry(db, id).await {
        Ok(reviewed) => reviewed,
        Err(error) => return Err(error),
    };
    if !api_policy::can_complete_review(reviewed) {
        return Ok(false);
    }
    let changed = match mark_inquiry_closed(db, id).await {
        Ok(changed) => changed,
        Err(error) => return Err(error),
    };
    if let Err(error) = commit(db, "close_inquiry").await {
        return Err(error);
    }
    Ok(changed)
}

// TRUSTED: selects open reports on public posts. `reports` filters the flags again.
#[verifier::external_body]
async fn query_reports(db: &mut ApiTx) -> (result: Result<Vec<Report>, ApiError>)
    ensures
        world(final(db)) == world(old(db)),
        result matches Err(error) ==> error == ApiError::Database,
{
    store::reports(db.connection()?).await.map_err(log_failure)
}

// TRUSTED: selects open inquiries. `inquiries` filters the flag again.
#[verifier::external_body]
async fn query_inquiries(db: &mut ApiTx) -> (result: Result<Vec<Inquiry>, ApiError>)
    ensures
        world(final(db)) == world(old(db)),
        result matches Err(error) ==> error == ApiError::Database,
{
    store::inquiries(db.connection()?).await.map_err(log_failure)
}

// TRUSTED: finds and locks the post only while it is public.
#[verifier::external_body]
async fn lock_visible_post(db: &mut ApiTx, post: u128) -> (result: Result<Option<bool>, ApiError>)
    ensures
        world(final(db)) == world(old(db)),
        match result {
            Ok(Some(hidden)) => !hidden && crate::state::is_public(world(old(db)).pending, post),
            Ok(None) => !crate::state::is_public(world(old(db)).pending, post),
            Err(error) => error == ApiError::Database,
        },
{
    store::lock_visible_post(db.connection()?, Uuid::from_u128(post))
        .await
        .map_err(log_failure)
}

// TRUSTED: takes the lock that serializes reports, so the limit stays true, then reads whether the
// member's report of the post remains, today's count and the limit.
#[verifier::external_body]
async fn report_usage(db: &mut ApiTx, post: u128, uid: &str) -> (result: Result<(bool, i32, i32), ApiError>)
    ensures
        world(final(db)) == world(old(db)),
        match result {
            Ok((reported, used, limit)) => {
                let data = world(old(db)).pending;
                &&& reported == crate::moderation_spec::reported_by(data, post, uid@)
                &&& used == crate::state::daily_count(data.daily_reports, uid@)
                &&& limit == data.daily_report_limit
            },
            Err(error) => error == ApiError::Database,
        },
{
    let (today, reported, used, limit) =
        store::report_usage(db.connection()?, Uuid::from_u128(post), uid)
            .await
            .map_err(log_failure)?;
    db.today = Some(today);
    Ok((reported, used, limit))
}

// TRUSTED: inserts the member's first report of the post under a new ID and stores today's count.
#[verifier::external_body]
async fn record_report(db: &mut ApiTx, post: u128, reporter: &str, reason: &str, count: i32) -> (result: Result<(), ApiError>)
    requires
        !crate::moderation_spec::reported_by(world(old(db)).pending, post, reporter@),
        count == crate::state::daily_count(world(old(db)).pending.daily_reports, reporter@) + 1,
    ensures
        world(final(db)).db == world(old(db)).db,
        match result {
            Ok(()) => report_recorded(world(old(db)).pending, world(final(db)).pending, post, reporter@, reason@),
            Err(error) => error == ApiError::Database,
        },
{
    let day = db.today.ok_or(ApiError::Database)?;
    store::record_report(db.connection()?, Uuid::from_u128(post), reporter, reason, day, count)
        .await
        .map_err(log_failure)
}

// TRUSTED: locks the post and reads whether it is hidden.
#[verifier::external_body]
async fn lock_post_for_moderation(db: &mut ApiTx, post: u128) -> (result: Result<Option<bool>, ApiError>)
    ensures
        world(final(db)) == world(old(db)),
        match result {
            Ok(Some(hidden)) => world(old(db)).pending.posts.contains_key(post)
                && world(old(db)).pending.posts[post].hidden == hidden,
            Ok(None) => !world(old(db)).pending.posts.contains_key(post),
            Err(error) => error == ApiError::Database,
        },
{
    store::lock_post_for_moderation(db.connection()?, Uuid::from_u128(post))
        .await
        .map_err(log_failure)
}

// TRUSTED: hides the post only while it is public.
#[verifier::external_body]
async fn mark_hidden(db: &mut ApiTx, post: u128) -> (result: Result<bool, ApiError>)
    ensures
        world(final(db)).db == world(old(db)).db,
        match result {
            Ok(changed) => {
                let before = world(old(db)).pending;
                &&& changed == crate::state::is_public(before, post)
                &&& world(final(db)).pending == if changed {
                    Data { posts: before.posts.insert(post, PostRow { hidden: true, ..before.posts[post] }), ..before }
                } else {
                    before
                }
            },
            Err(error) => error == ApiError::Database,
        },
{
    store::hide_post(db.connection()?, Uuid::from_u128(post))
        .await
        .map_err(log_failure)
}

// TRUSTED: appends one audit row.
#[verifier::external_body]
async fn log_action(db: &mut ApiTx, actor: &str, post: u128, action: &str) -> (result: Result<(), ApiError>)
    ensures
        world(final(db)).db == world(old(db)).db,
        match result {
            Ok(()) => world(final(db)).pending == (Data {
                actions: world(old(db)).pending.actions.push((actor@, post, action@)),
                ..world(old(db)).pending
            }),
            Err(error) => error == ApiError::Database,
        },
{
    store::log_action(db.connection()?, actor, Uuid::from_u128(post), action)
        .await
        .map_err(log_failure)
}

// TRUSTED: marks every open report on the post as reviewed.
#[verifier::external_body]
async fn close_post_reports(db: &mut ApiTx, post: u128) -> (result: Result<(), ApiError>)
    ensures
        world(final(db)).db == world(old(db)).db,
        match result {
            Ok(()) => world(final(db)).pending == (Data {
                reports: world(old(db)).pending.reports.map_values(|row: ReportRow|
                    if row.post == post { ReportRow { reviewed: true, ..row } } else { row }),
                ..world(old(db)).pending
            }),
            Err(error) => error == ApiError::Database,
        },
{
    store::close_post_reports(db.connection()?, Uuid::from_u128(post))
        .await
        .map_err(log_failure)
}

// TRUSTED: locks the report and reads whether it is reviewed.
#[verifier::external_body]
async fn lock_report(db: &mut ApiTx, report: u128) -> (result: Result<Option<bool>, ApiError>)
    ensures
        world(final(db)) == world(old(db)),
        match result {
            Ok(Some(reviewed)) => world(old(db)).pending.reports.contains_key(report)
                && world(old(db)).pending.reports[report].reviewed == reviewed,
            Ok(None) => !world(old(db)).pending.reports.contains_key(report),
            Err(error) => error == ApiError::Database,
        },
{
    store::lock_report(db.connection()?, Uuid::from_u128(report))
        .await
        .map_err(log_failure)
}

// TRUSTED: marks an open report as reviewed and returns its post.
#[verifier::external_body]
async fn close_report(db: &mut ApiTx, report: u128) -> (result: Result<Option<u128>, ApiError>)
    ensures
        world(final(db)).db == world(old(db)).db,
        match result {
            Ok(Some(post)) => {
                let before = world(old(db)).pending;
                &&& open_report(before, report)
                &&& post == before.reports[report].post
                &&& world(final(db)).pending == (Data {
                    reports: before.reports.insert(report, ReportRow { reviewed: true, ..before.reports[report] }),
                    ..before
                })
            },
            Ok(None) => !open_report(world(old(db)).pending, report)
                && world(final(db)).pending == world(old(db)).pending,
            Err(error) => error == ApiError::Database,
        },
{
    let post = store::close_report(db.connection()?, Uuid::from_u128(report))
        .await
        .map_err(log_failure)?;
    Ok(post.map(|post| post.as_u128()))
}

// TRUSTED: renames the tag, keeping its ID and category. The unique keys on both names refuse a
// duplicate.
#[verifier::external_body]
async fn update_tag(db: &mut ApiTx, tag: u128, ja: &str, en: &str) -> (result: Result<Option<Tag>, ApiError>)
    ensures
        world(final(db)).db == world(old(db)).db,
        match result {
            Ok(Some(_)) => world(old(db)).pending.tags.contains_key(tag)
                && !name_taken(world(old(db)).pending, ja@, en@, Some(tag))
                && world(final(db)).pending == tag_renamed(world(old(db)).pending, tag, ja@, en@),
            Ok(None) => !world(old(db)).pending.tags.contains_key(tag),
            Err(ApiError::TagExists) => name_taken(world(old(db)).pending, ja@, en@, Some(tag)),
            Err(error) => error == ApiError::Database,
        },
{
    store::update_tag(db.connection()?, Uuid::from_u128(tag), ja, en)
        .await
        .map_err(tag_error)
}

// TRUSTED: takes the catalog lock, so the count stays true until commit.
#[verifier::external_body]
async fn lock_tag_catalog(db: &mut ApiTx) -> (result: Result<i64, ApiError>)
    ensures
        world(final(db)) == world(old(db)),
        match result {
            Ok(count) => count == world(old(db)).pending.tags.len(),
            Err(error) => error == ApiError::Database,
        },
{
    store::lock_tag_catalog(db.connection()?).await.map_err(log_failure)
}

// TRUSTED: inserts one tag under a new ID. The unique keys on both names refuse a duplicate.
#[verifier::external_body]
async fn insert_tag(db: &mut ApiTx, ja: &str, en: &str, category: &str) -> (result: Result<(Tag, u128), ApiError>)
    ensures
        world(final(db)).db == world(old(db)).db,
        match result {
            Ok((_, tag)) => !name_taken(world(old(db)).pending, ja@, en@, None)
                && tag_added(world(old(db)).pending, world(final(db)).pending, tag, ja@, en@, category@),
            Err(ApiError::TagExists) => name_taken(world(old(db)).pending, ja@, en@, None),
            Err(error) => error == ApiError::Database,
        },
{
    let tag = store::insert_tag(db.connection()?, ja, en, category)
        .await
        .map_err(tag_error)?;
    let id = tag.id.as_u128();
    Ok((tag, id))
}

// TRUSTED: takes the intake lock and counts the inquiries of the past hour by the database clock.
#[verifier::external_body]
async fn lock_inquiry_intake(db: &mut ApiTx) -> (result: Result<i64, ApiError>)
    ensures
        world(final(db)) == world(old(db)),
        match result {
            Ok(count) => count == world(old(db)).pending.recent_inquiries,
            Err(error) => error == ApiError::Database,
        },
{
    let (checked_at, count) = store::lock_inquiry_intake(db.connection()?)
        .await
        .map_err(log_failure)?;
    db.checked_at = Some(checked_at);
    Ok(count)
}

// TRUSTED: inserts one open inquiry, dated by the intake above, under a new ID.
#[verifier::external_body]
async fn insert_inquiry(db: &mut ApiTx, reply_to: &str, body: &str) -> (result: Result<(), ApiError>)
    ensures
        world(final(db)).db == world(old(db)).db,
        match result {
            Ok(()) => inquiry_added(world(old(db)).pending, world(final(db)).pending, reply_to@, body@),
            Err(error) => error == ApiError::Database,
        },
{
    let checked_at = db.checked_at.ok_or(ApiError::Database)?;
    store::insert_inquiry(db.connection()?, reply_to, body, checked_at)
        .await
        .map_err(log_failure)
}

// TRUSTED: locks the inquiry and reads whether it is reviewed.
#[verifier::external_body]
async fn lock_inquiry(db: &mut ApiTx, id: u128) -> (result: Result<Option<bool>, ApiError>)
    ensures
        world(final(db)) == world(old(db)),
        match result {
            Ok(Some(reviewed)) => world(old(db)).pending.inquiries.contains_key(id)
                && world(old(db)).pending.inquiries[id].reviewed == reviewed,
            Ok(None) => !world(old(db)).pending.inquiries.contains_key(id),
            Err(error) => error == ApiError::Database,
        },
{
    store::lock_inquiry(db.connection()?, Uuid::from_u128(id))
        .await
        .map_err(log_failure)
}

// TRUSTED: marks an open inquiry as reviewed.
#[verifier::external_body]
async fn mark_inquiry_closed(db: &mut ApiTx, id: u128) -> (result: Result<bool, ApiError>)
    ensures
        world(final(db)).db == world(old(db)).db,
        match result {
            Ok(changed) => {
                let before = world(old(db)).pending;
                &&& changed == open_inquiry(before, id)
                &&& world(final(db)).pending == if changed { inquiry_closed(before, id) } else { before }
            },
            Err(error) => error == ApiError::Database,
        },
{
    store::close_inquiry(db.connection()?, Uuid::from_u128(id))
        .await
        .map_err(log_failure)
}

} // verus!
