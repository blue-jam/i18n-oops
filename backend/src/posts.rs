//! Publishing, deleting and reading posts: the production code and its database calls. The
//! specification is in `posts_spec.rs`.

// Verus reads explicit early returns and nested `if let`, not every `?` or let chain.
#![allow(clippy::question_mark, clippy::collapsible_if)]

use sqlx::types::Uuid;
use time::{OffsetDateTime, format_description::well_known::Rfc3339};
use vstd::prelude::*;

use crate::api_policy::{self, PostContentCheck, RestrictedOperation, TextMetrics};
#[cfg(verus_only)]
use crate::db::world;
use crate::db::{ApiError, ApiTx, begin, commit, log_failure, require_locked_role, require_role};
use crate::images::StoredImage;
use crate::input;
use crate::models::{Post, PostPage, post_author, post_hidden, post_key};
#[cfg(verus_only)]
use crate::models::{post_author_spec, post_hidden_spec, post_key_spec};
#[cfg(verus_only)]
use crate::posts_spec::{
    all_known, alt_metrics, check_daily_slot_contract, create_post_contract, delete_post_contract,
    erased, hidden_posts_contract, images_added, page_contract, precedes, public_image_contract,
    public_post_contract, published, set_post_tags_contract, slot_taken, valid_content,
};
#[allow(unused_imports)] // Named only in contracts.
use crate::state::{Data, PostRow};
#[cfg(verus_only)]
#[allow(unused_imports)] // Named only in contracts.
use crate::state::{daily_count, views};
use crate::store::posts as store;

/// Where a page starts, as the cursor of the previous page named it.
pub struct Cursor {
    score: Option<i64>,
    before: Option<(OffsetDateTime, Uuid)>,
}

pub struct Filter<'a> {
    pub author: Option<&'a str>,
    pub tags: &'a [Uuid],
    pub popular: bool,
}

fn parse_cursor(after: Option<&str>, popular: bool) -> Result<Cursor, ApiError> {
    let (score, after) = if popular && let Some(cursor) = after {
        let (score, after) = cursor.split_once(':').ok_or(ApiError::InvalidCursor)?;
        (
            Some(score.parse::<i64>().map_err(|_| ApiError::InvalidCursor)?),
            Some(after),
        )
    } else {
        (None, after)
    };
    let before = after
        .map(|value| {
            let split =
                api_policy::cursor_split_index(value.as_bytes()).ok_or(ApiError::InvalidCursor)?;
            let (date, id) = (&value[..split], &value[split + 1..]);
            Ok((
                OffsetDateTime::parse(date, &Rfc3339).map_err(|_| ApiError::InvalidCursor)?,
                id.parse().map_err(|_| ApiError::InvalidCursor)?,
            ))
        })
        .transpose()?;
    Ok(Cursor { score, before })
}

/// One page of the public timeline.
pub async fn list(
    db: &mut ApiTx,
    after: Option<&str>,
    author: Option<&str>,
    tags: &[Uuid],
    popular: bool,
) -> Result<PostPage, ApiError> {
    if tags.len() > api_policy::MAX_BASIC_TAGS as usize {
        return Err(ApiError::InvalidTags);
    }
    let cursor = parse_cursor(after, popular)?;
    let preceding = cursor.before.map(|(date, id)| {
        (
            cursor.score.unwrap_or(0),
            date.unix_timestamp_nanos(),
            id.as_u128(),
        )
    });
    let author = author.map(str::to_ascii_lowercase);
    let filter = Filter {
        author: author.as_deref(),
        tags,
        popular,
    };
    let (items, has_more) = select_page(db, &filter, &cursor, preceding).await?;
    let next_cursor = items.last().filter(|_| has_more).map(|item| {
        let cursor = format!(
            "{}|{}",
            item.created_at
                .format(&Rfc3339)
                .expect("Post creation dates fit RFC 3339"),
            item.id
        );
        if popular {
            format!("{}:{cursor}", item.score)
        } else {
            cursor
        }
    });
    Ok(PostPage { items, next_cursor })
}

verus! {

pub uninterp spec fn filter_author(filter: &Filter) -> Option<Seq<char>>;

// TRUSTED: reads the author filter.
#[verifier::external_body]
fn author_of<'a>(filter: &Filter<'a>) -> (author: Option<&'a str>)
    ensures
        match author {
            Some(author) => filter_author(filter) == Some(author@),
            None => filter_author(filter) is None,
        },
{
    filter.author
}

fn key_precedes(newer: (i64, i128, u128), older: (i64, i128, u128)) -> (result: bool)
    ensures
        result == precedes(newer, older),
{
    newer.0 > older.0 || (newer.0 == older.0
        && api_policy::timeline_key_precedes((newer.1, newer.2), (older.1, older.2)))
}

/// Keeps the visible rows of one query and refuses rows that are out of order.
async fn select_page(db: &mut ApiTx, filter: &Filter<'_>, cursor: &Cursor, preceding: Option<(i64, i128, u128)>) -> (result: Result<(Vec<Post>, bool), ApiError>)
    ensures
        world(final(db)) == world(old(db)),
        page_contract(filter_author(filter), preceding, result),
{
    let mut rows = match query_posts(db, filter, cursor).await {
        Ok(rows) => rows,
        Err(error) => return Err(error),
    };
    let author = author_of(filter);
    let (length, has_more) = api_policy::page_size(rows.len());
    rows.truncate(length);
    let mut previous = preceding;
    let mut index: usize = 0;
    while index < rows.len()
        invariant
            world(db) == world(old(db)),
            index <= rows@.len() <= 12,
            match author {
                Some(author) => filter_author(filter) == Some(author@),
                None => filter_author(filter) is None,
            },
            forall|i: int| 0 <= i < index ==> !post_hidden_spec(&#[trigger] rows@[i]),
            author is Some ==> forall|i: int| 0 <= i < index
                ==> post_author_spec(&#[trigger] rows@[i]) == filter_author(filter),
            forall|i: int| 0 < i < index
                ==> precedes(post_key_spec(&rows@[i - 1]), #[trigger] post_key_spec(&rows@[i])),
            preceding is Some && index > 0 ==> precedes(preceding->0, post_key_spec(&rows@[0])),
            index == 0 ==> previous == preceding,
            index > 0 ==> previous == Some(post_key_spec(&rows@[index - 1])),
        decreases rows@.len() - index,
    {
        let post = &rows[index];
        if !api_policy::listed_post_visible(post_hidden(post), author, post_author(post)) {
            return Err(corrupt_page());
        }
        let key = post_key(post);
        if let Some(previous) = previous {
            if !key_precedes(previous, key) {
                return Err(corrupt_page());
            }
        }
        previous = Some(key);
        index += 1;
    }
    Ok((rows, has_more))
}

// TRUSTED: only logs that the query broke its own filter or order.
#[verifier::external_body]
fn corrupt_page() -> (error: ApiError)
    ensures
        error == ApiError::Database,
{
    tracing::error!("Post timeline returned hidden, unrequested or out-of-order rows");
    ApiError::Database
}

pub async fn public_post(db: &mut ApiTx, post: u128) -> (result: Result<Option<Post>, ApiError>)
    ensures
        world(final(db)) == world(old(db)),
        public_post_contract(result),
{
    match query_post(db, post).await {
        Ok(Some(row)) => if api_policy::public_post_visible(post_hidden(&row)) {
            Ok(Some(row))
        } else {
            Ok(None)
        },
        Ok(None) => Ok(None),
        Err(error) => Err(error),
    }
}

pub async fn hidden_posts(db: &mut ApiTx, actor: &str) -> (result: Result<Vec<Post>, ApiError>)
    ensures
        world(final(db)) == world(old(db)),
        hidden_posts_contract(world(old(db)).db, actor@, result),
{
    proof {
        reveal_strlit("member");
        reveal_strlit("admin");
    }
    if let Err(error) = require_role(db, actor, RestrictedOperation::DeletePost).await {
        return Err(error);
    }
    query_hidden_posts(db, actor).await
}

pub async fn public_image(db: &mut ApiTx, image: u128, variant: &str) -> (result: Result<Option<Vec<u8>>, ApiError>)
    ensures
        world(final(db)) == world(old(db)),
        public_image_contract(world(old(db)).db, image, variant@, result),
{
    let Some(thumbnail) = api_policy::image_variant(variant) else {
        return Ok(None);
    };
    match query_image(db, image, thumbnail).await {
        Ok(Some((bytes, hidden))) => if api_policy::public_post_visible(hidden) {
            Ok(Some(bytes))
        } else {
            Ok(None)
        },
        Ok(None) => Ok(None),
        Err(error) => Err(error),
    }
}

pub async fn delete_post(db: &mut ApiTx, actor: &str, post: u128) -> (result: Result<bool, ApiError>)
    ensures
        delete_post_contract(world(old(db)).db, world(final(db)).db, actor@, post, result),
{
    proof {
        reveal_strlit("member");
        reveal_strlit("admin");
    }
    if let Err(error) = begin(db).await {
        return Err(error);
    }
    if let Err(error) = require_locked_role(db, actor, RestrictedOperation::DeletePost).await {
        return Err(error);
    }
    let (owner, hidden) = match lock_owner(db, post, actor, true).await {
        Ok(Some(row)) => row,
        Ok(None) => return Ok(false),
        Err(error) => return Err(error),
    };
    if !api_policy::owner_can_change_post(actor, owner.as_str(), hidden, true) {
        return Ok(false);
    }
    if let Err(error) = delete_owned(db, post, actor).await {
        return Err(error);
    }
    if let Err(error) = commit(db, "delete_post").await {
        return Err(error);
    }
    Ok(true)
}

pub async fn set_post_tags(db: &mut ApiTx, actor: &str, post: u128, tags: &[u128]) -> (result: Result<bool, ApiError>)
    ensures
        set_post_tags_contract(world(old(db)).db, world(final(db)).db, actor@, post, tags@, result),
{
    proof {
        reveal_strlit("member");
        reveal_strlit("admin");
    }
    if let Err(error) = begin(db).await {
        return Err(error);
    }
    if let Err(error) = require_locked_role(db, actor, RestrictedOperation::SetPostTags).await {
        return Err(error);
    }
    let (owner, hidden) = match lock_owner(db, post, actor, false).await {
        Ok(Some(row)) => row,
        Ok(None) => return Ok(false),
        Err(error) => return Err(error),
    };
    if !api_policy::owner_can_change_post(actor, owner.as_str(), hidden, false) {
        return Ok(false);
    }
    let Some(normalized) = api_policy::normalize_tag_ids(tags) else {
        return Err(ApiError::InvalidTags);
    };
    if let Err(error) = delete_tags(db, post) .await {
        return Err(error);
    }
    let inserted = match insert_tags(db, post, &normalized).await {
        Ok(inserted) => inserted,
        Err(error) => return Err(error),
    };
    proof {
        same_tags(tags@, normalized@, world(old(db)).db);
    }
    if !api_policy::all_tags_persisted(normalized.len(), inserted) {
        return Err(ApiError::InvalidTags);
    }
    assert(world(db).pending.post_tags =~= world(old(db)).db.post_tags.insert(post, tags@.to_set()));
    if let Err(error) = commit(db, "set_post_tags").await {
        return Err(error);
    }
    Ok(true)
}

/// Normalizing keeps the requested set, so what holds for one list holds for the other.
proof fn same_tags(requested: Seq<u128>, normalized: Seq<u128>, data: Data)
    requires
        crate::api_policy_spec::same_tag_set_u128(requested, normalized),
    ensures
        normalized.to_set() == requested.to_set(),
        all_known(data, normalized) == all_known(data, requested),
{
    assert forall|tag: u128| normalized.to_set().contains(tag) == requested.to_set().contains(tag) by {
        if normalized.contains(tag) {
            let i = choose|i: int| 0 <= i < normalized.len() && normalized[i] == tag;
            assert(requested.contains(normalized[i]));
        }
        if requested.contains(tag) {
            let i = choose|i: int| 0 <= i < requested.len() && requested[i] == tag;
            assert(normalized.contains(requested[i]));
        }
    }
    assert(normalized.to_set() =~= requested.to_set());
    if all_known(data, normalized) {
        assert forall|i: int| 0 <= i < requested.len() implies data.tags.contains_key(#[trigger] requested[i]) by {
            assert(normalized.contains(requested[i]));
            let j = choose|j: int| 0 <= j < normalized.len() && normalized[j] == requested[i];
            assert(data.tags.contains_key(normalized[j]));
        }
    }
    if all_known(data, requested) {
        assert forall|i: int| 0 <= i < normalized.len() implies data.tags.contains_key(#[trigger] normalized[i]) by {
            assert(requested.contains(normalized[i]));
            let j = choose|j: int| 0 <= j < requested.len() && requested[j] == normalized[i];
            assert(data.tags.contains_key(requested[j]));
        }
    }
}

/// The text limits of one post, shared by publishing and translation.
pub fn check_content(body: &str, language: &str, alts: &[String]) -> (result: Result<(), ApiError>)
    ensures
        match result {
            Ok(()) => valid_content(body@, language@, views(alts@)),
            Err(ApiError::InvalidBody) | Err(ApiError::InvalidLanguage) | Err(ApiError::InvalidAlt) =>
                !valid_content(body@, language@, views(alts@)),
            Err(_) => false,
        },
{
    let body_metrics = input::text_metrics(body, api_policy::MAX_POST_BODY_BYTES);
    let mut metrics: Vec<TextMetrics> = Vec::new();
    let mut index: usize = 0;
    while index < alts.len()
        invariant
            index <= alts@.len(),
            metrics@ == alt_metrics(views(alts@)).take(index as int),
        decreases alts@.len() - index,
    {
        metrics.push(input::text_metrics(alts[index].as_str(), api_policy::MAX_ALT_BYTES));
        index += 1;
        assert(metrics@ =~= alt_metrics(views(alts@)).take(index as int));
    }
    assert(metrics@ =~= alt_metrics(views(alts@)));
    match api_policy::validate_post_content(
        input::is_blank(body),
        body_metrics,
        language,
        metrics.as_slice(),
    ) {
        PostContentCheck::Valid => Ok(()),
        PostContentCheck::InvalidBody => Err(ApiError::InvalidBody),
        PostContentCheck::InvalidLanguage => Err(ApiError::InvalidLanguage),
        PostContentCheck::InvalidAlt => Err(ApiError::InvalidAlt),
    }
}

/// Refuses a member whose slots for today are used up, before an upload costs image processing.
/// `create` takes the slot and checks again.
pub async fn check_daily_slot(db: &mut ApiTx, actor: &str) -> (result: Result<(), ApiError>)
    ensures
        world(final(db)) == world(old(db)),
        check_daily_slot_contract(world(old(db)).db, actor@, result),
{
    let (count, limit) = match read_daily_usage(db, actor).await {
        Ok(usage) => usage,
        Err(error) => return Err(error),
    };
    if api_policy::next_daily_count(count, limit).is_none() {
        return Err(ApiError::DailyLimit);
    }
    Ok(())
}

/// Publishes a post. The daily slot is taken in the same transaction, so a failure gives it back.
pub async fn create(db: &mut ApiTx, actor: &str, body: &str, language: &str, alts: &[String], images: Vec<StoredImage>, tags: &[u128]) -> (result: Result<u128, ApiError>)
    ensures
        create_post_contract(world(old(db)).db, world(final(db)).db, actor@, body@, language@, views(alts@), tags@, images@.len() as int, result),
{
    proof {
        reveal_strlit("member");
        reveal_strlit("admin");
    }
    if let Err(error) = check_content(body, language, alts) {
        return Err(error);
    }
    if !api_policy::image_fields_complete(images.len(), alts.len()) {
        return Err(ApiError::InvalidFields);
    }
    if let Err(error) = begin(db).await {
        return Err(error);
    }
    if let Err(error) = require_locked_role(db, actor, RestrictedOperation::PublishPost).await {
        return Err(error);
    }

    if let Err(error) = take_daily_slot(db, actor).await {
        return Err(error);
    }

    let post = match insert_post(db, actor, body, language).await {
        Ok(post) => post,
        Err(error) => return Err(error),
    };
    if let Err(error) = insert_images(db, post, alts, images).await {
        return Err(error);
    }
    let Some(normalized) = api_policy::normalize_tag_ids(tags) else {
        return Err(ApiError::InvalidTags);
    };
    let inserted = match insert_tags(db, post, &normalized).await {
        Ok(inserted) => inserted,
        Err(error) => return Err(error),
    };
    proof {
        same_tags(tags@, normalized@, world(old(db)).db);
    }
    if !api_policy::all_tags_persisted(normalized.len(), inserted) {
        return Err(ApiError::InvalidTags);
    }
    let ghost staged = world(db).pending;
    assert(staged.posts =~= world(old(db)).db.posts.insert(post, PostRow { owner: actor@, hidden: false, language: language@, body: body@ }));
    assert(published(world(old(db)).db, staged, actor@, post, body@, language@, views(alts@), tags@));
    if let Err(error) = commit(db, "create_post").await {
        return Err(error);
    }
    Ok(post)
}

/// Reserves one of today's slots. The unique key serializes the first reservation and later ones
/// use the locked counter, so rolling back the transaction gives the slot back.
async fn take_daily_slot(db: &mut ApiTx, actor: &str) -> (result: Result<(), ApiError>)
    ensures
        world(final(db)).db == world(old(db)).db,
        match result {
            Ok(()) => {
                let before = world(old(db)).pending;
                &&& 0 <= daily_count(before.daily_posts, actor@) < before.daily_post_limit
                &&& world(final(db)).pending == slot_taken(before, actor@)
            },
            Err(ApiError::DailyLimit) => !(0 <= daily_count(world(old(db)).pending.daily_posts, actor@)
                < world(old(db)).pending.daily_post_limit),
            Err(error) => error == ApiError::Database,
        },
{
    let limit = match daily_limit(db).await {
        Ok(limit) => limit,
        Err(error) => return Err(error),
    };
    let Some(first) = api_policy::next_daily_count(0, limit) else {
        return Err(ApiError::DailyLimit);
    };
    match insert_first_slot(db, actor, first).await {
        Ok(true) => Ok(()),
        Ok(false) => {
            let count = match lock_daily_count(db, actor).await {
                Ok(count) => count,
                Err(error) => return Err(error),
            };
            let Some(next) = api_policy::next_daily_count(count, limit) else {
                return Err(ApiError::DailyLimit);
            };
            set_daily_count(db, actor, next).await
        }
        Err(error) => Err(error),
    }
}

// TRUSTED: POST_FIELDS selects the hidden flag, sort key and author of each row. The query
// filters and orders, and `select_page` checks the result again.
#[verifier::external_body]
async fn query_posts(db: &mut ApiTx, filter: &Filter<'_>, cursor: &Cursor) -> (result: Result<Vec<Post>, ApiError>)
    ensures
        world(final(db)) == world(old(db)),
        result matches Err(error) ==> error == ApiError::Database,
{
    store::list(
        &db.pool,
        cursor.before,
        filter.author,
        filter.tags,
        filter.popular,
        cursor.score,
    )
    .await
    .map_err(log_failure)
}

// TRUSTED: selects one post by ID.
#[verifier::external_body]
async fn query_post(db: &mut ApiTx, post: u128) -> (result: Result<Option<Post>, ApiError>)
    ensures
        world(final(db)) == world(old(db)),
        result matches Err(error) ==> error == ApiError::Database,
{
    store::public_post(&db.pool, Uuid::from_u128(post))
        .await
        .map_err(log_failure)
}

// TRUSTED: selects the hidden posts whose owner is the UID. The integration test covers others'
// and public posts.
#[verifier::external_body]
async fn query_hidden_posts(db: &mut ApiTx, uid: &str) -> (result: Result<Vec<Post>, ApiError>)
    ensures
        world(final(db)) == world(old(db)),
        result matches Err(error) ==> error == ApiError::Database,
{
    store::hidden_owned(&db.pool, uid).await.map_err(log_failure)
}

// TRUSTED: joins the image to its post and returns that post's hidden flag.
#[verifier::external_body]
async fn query_image(db: &mut ApiTx, image: u128, thumbnail: bool) -> (result: Result<Option<(Vec<u8>, bool)>, ApiError>)
    ensures
        world(final(db)) == world(old(db)),
        match result {
            Ok(Some((_, hidden))) => world(old(db)).db.images.contains_key(image)
                && world(old(db)).db.posts.contains_key(world(old(db)).db.images[image])
                && world(old(db)).db.posts[world(old(db)).db.images[image]].hidden == hidden,
            Ok(None) => true,
            Err(error) => error == ApiError::Database,
        },
{
    store::public_image(&db.pool, Uuid::from_u128(image), thumbnail)
        .await
        .map_err(log_failure)
}

// TRUSTED: locks and returns a post row's stored owner and hidden flag, and finds the row whenever
// the UID owns it and it is in scope. That the returned owner is the actor is checked in Rust.
#[verifier::external_body]
async fn lock_owner(db: &mut ApiTx, post: u128, uid: &str, include_hidden: bool) -> (result: Result<Option<(String, bool)>, ApiError>)
    ensures
        world(final(db)) == world(old(db)),
        match result {
            Ok(Some(row)) => world(old(db)).pending.posts.contains_key(post)
                && world(old(db)).pending.posts[post].owner == row.0@
                && world(old(db)).pending.posts[post].hidden == row.1
                && (include_hidden || !row.1),
            Ok(None) => !(world(old(db)).pending.posts.contains_key(post)
                && world(old(db)).pending.posts[post].owner == uid@
                && (include_hidden || !world(old(db)).pending.posts[post].hidden)),
            Err(error) => error == ApiError::Database,
        },
{
    store::lock_owner(db.connection()?, Uuid::from_u128(post), uid, include_hidden)
        .await
        .map_err(log_failure)
}

// TRUSTED: deletes the owned post. The foreign keys in migrations/ delete what belongs to it.
#[verifier::external_body]
async fn delete_owned(db: &mut ApiTx, post: u128, uid: &str) -> (result: Result<(), ApiError>)
    requires
        world(old(db)).pending.posts.contains_key(post),
        world(old(db)).pending.posts[post].owner == uid@,
    ensures
        world(final(db)).db == world(old(db)).db,
        match result {
            Ok(()) => erased(world(old(db)).pending, world(final(db)).pending, post),
            Err(error) => error == ApiError::Database,
        },
{
    store::delete_owned(db.connection()?, Uuid::from_u128(post), uid)
        .await
        .map_err(log_failure)
}

// TRUSTED: deletes every tag link of one post.
#[verifier::external_body]
async fn delete_tags(db: &mut ApiTx, post: u128) -> (result: Result<(), ApiError>)
    ensures
        world(final(db)).db == world(old(db)).db,
        match result {
            Ok(()) => world(final(db)).pending == (Data {
                post_tags: world(old(db)).pending.post_tags.remove(post),
                ..world(old(db)).pending
            }),
            Err(error) => error == ApiError::Database,
        },
{
    store::delete_tags(db.connection()?, Uuid::from_u128(post))
        .await
        .map_err(log_failure)
}

// TRUSTED: links the post, which has no tag links yet, to each listed tag that exists. The list
// has no duplicates, so the row count equals its length exactly when every tag exists.
#[verifier::external_body]
async fn insert_tags(db: &mut ApiTx, post: u128, tags: &[u128]) -> (result: Result<u64, ApiError>)
    requires
        crate::api_policy_spec::strictly_sorted_u128(tags@),
    ensures
        world(final(db)).db == world(old(db)).db,
        match result {
            Ok(inserted) => {
                &&& inserted == tags@.len() <==> all_known(world(old(db)).pending, tags@)
                &&& all_known(world(old(db)).pending, tags@) ==> world(final(db)).pending == (Data {
                    post_tags: world(old(db)).pending.post_tags.insert(post, tags@.to_set()),
                    ..world(old(db)).pending
                })
            },
            Err(error) => error == ApiError::Database,
        },
{
    let tags: Vec<Uuid> = tags.iter().map(|&tag| Uuid::from_u128(tag)).collect();
    store::insert_tags(db.connection()?, Uuid::from_u128(post), &tags)
        .await
        .map_err(log_failure)
}

// TRUSTED: reads the site setting.
#[verifier::external_body]
async fn daily_limit(db: &mut ApiTx) -> (result: Result<i32, ApiError>)
    ensures
        world(final(db)) == world(old(db)),
        match result {
            Ok(limit) => limit == world(old(db)).pending.daily_post_limit,
            Err(error) => error == ApiError::Database,
        },
{
    store::daily_limit(db.connection()?).await.map_err(log_failure)
}

// TRUSTED: inserts today's counter unless the UID already has one.
#[verifier::external_body]
async fn insert_first_slot(db: &mut ApiTx, uid: &str, count: i32) -> (result: Result<bool, ApiError>)
    ensures
        world(final(db)).db == world(old(db)).db,
        match result {
            Ok(true) => !world(old(db)).pending.daily_posts.contains_key(uid@)
                && world(final(db)).pending == (Data {
                    daily_posts: world(old(db)).pending.daily_posts.insert(uid@, count as int),
                    ..world(old(db)).pending
                }),
            Ok(false) => world(old(db)).pending.daily_posts.contains_key(uid@)
                && world(final(db)).pending == world(old(db)).pending,
            Err(error) => error == ApiError::Database,
        },
{
    store::insert_first_slot(db.connection()?, uid, count)
        .await
        .map_err(log_failure)
}

// TRUSTED: locks and reads today's counter.
#[verifier::external_body]
async fn lock_daily_count(db: &mut ApiTx, uid: &str) -> (result: Result<i32, ApiError>)
    ensures
        world(final(db)) == world(old(db)),
        match result {
            Ok(count) => count == daily_count(world(old(db)).pending.daily_posts, uid@),
            Err(error) => error == ApiError::Database,
        },
{
    store::lock_daily_count(db.connection()?, uid)
        .await
        .map_err(log_failure)
}

// TRUSTED: overwrites today's counter.
#[verifier::external_body]
async fn set_daily_count(db: &mut ApiTx, uid: &str, count: i32) -> (result: Result<(), ApiError>)
    ensures
        world(final(db)).db == world(old(db)).db,
        match result {
            Ok(()) => world(final(db)).pending == (Data {
                daily_posts: world(old(db)).pending.daily_posts.insert(uid@, count as int),
                ..world(old(db)).pending
            }),
            Err(error) => error == ApiError::Database,
        },
{
    store::set_daily_count(db.connection()?, uid, count)
        .await
        .map_err(log_failure)
}

// TRUSTED: reads the committed counter of today, zero without one, and the site setting.
#[verifier::external_body]
async fn read_daily_usage(db: &mut ApiTx, uid: &str) -> (result: Result<(i32, i32), ApiError>)
    ensures
        world(final(db)) == world(old(db)),
        match result {
            Ok((count, limit)) => count == daily_count(world(old(db)).db.daily_posts, uid@)
                && limit == world(old(db)).db.daily_post_limit,
            Err(error) => error == ApiError::Database,
        },
{
    store::daily_usage(&db.pool, uid).await.map_err(log_failure)
}

// TRUSTED: a random version 4 UUID is taken to be unused. The primary key refuses a repeat.
#[verifier::external_body]
async fn insert_post(db: &mut ApiTx, uid: &str, body: &str, language: &str) -> (result: Result<u128, ApiError>)
    ensures
        world(final(db)).db == world(old(db)).db,
        match result {
            Ok(post) => !world(old(db)).pending.posts.contains_key(post)
                && world(final(db)).pending == (Data {
                    posts: world(old(db)).pending.posts.insert(
                        post,
                        PostRow { owner: uid@, hidden: false, language: language@, body: body@ },
                    ),
                    ..world(old(db)).pending
                }),
            Err(error) => error == ApiError::Database,
        },
{
    let id = Uuid::new_v4();
    store::insert_post(db.connection()?, id, uid, body, language)
        .await
        .map_err(log_failure)?;
    Ok(id.as_u128())
}

// TRUSTED: inserts one image row per pair, in order, under new IDs.
#[verifier::external_body]
async fn insert_images(db: &mut ApiTx, post: u128, alts: &[String], images: Vec<StoredImage>) -> (result: Result<(), ApiError>)
    requires
        alts@.len() == images@.len(),
    ensures
        world(final(db)).db == world(old(db)).db,
        match result {
            Ok(()) => {
                let before = world(old(db)).pending;
                let after = world(final(db)).pending;
                &&& after == Data { alts: before.alts.insert(post, views(alts@)), images: after.images, ..before }
                &&& images_added(before.images, after.images, post)
            },
            Err(error) => error == ApiError::Database,
        },
{
    let connection = db.connection()?;
    for (position, (alt, image)) in alts.iter().zip(images).enumerate() {
        store::insert_image(
            connection,
            Uuid::from_u128(post),
            position as i16,
            alt,
            image,
        )
        .await
        .map_err(log_failure)?;
    }
    Ok(())
}

} // verus!
