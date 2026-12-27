use sqlx::PgPool;
use time::{OffsetDateTime, format_description::well_known::Rfc3339};
use uuid::Uuid;

use crate::{
    api_policy::{self, PostContentCheck, RestrictedOperation},
    identity::Identity,
    images::StoredImage,
    input::bounded_metrics,
    models::{Post, PostPage},
    service_error::{Result, db_error},
    store::posts as store,
    transaction::commit,
};

pub async fn list(
    pool: &PgPool,
    after: Option<&str>,
    author: Option<&str>,
    tags: &[Uuid],
    popular: bool,
) -> Result<PostPage> {
    if tags.len() > api_policy::MAX_BASIC_TAGS as usize {
        return Err("invalid_tags".into());
    }
    let (score, after) = if popular && let Some(cursor) = after {
        let (score, after) = cursor.split_once(':').ok_or("invalid_cursor")?;
        (
            Some(score.parse::<i64>().map_err(|_| "invalid_cursor")?),
            Some(after),
        )
    } else {
        (None, after)
    };
    let before = after.map(parse_cursor).transpose()?;
    let author = author.map(str::to_ascii_lowercase);
    let mut items = store::list(pool, before, author.as_deref(), tags, popular, score)
        .await
        .map_err(db_error)?;
    items.retain(|item| {
        api_policy::listed_post_visible(
            item.hidden,
            author.as_deref(),
            item.author.as_ref().map(|author| author.user_id.as_str()),
        )
    });
    let mut preceding = before.map(|(date, id)| {
        (
            score.unwrap_or(0),
            date.unix_timestamp_nanos(),
            id.as_u128(),
        )
    });
    for post in &items {
        let key = (
            post.score,
            post.created_at.unix_timestamp_nanos(),
            post.id.as_u128(),
        );
        if preceding.is_some_and(|previous| {
            previous.0 < key.0
                || (previous.0 == key.0
                    && !api_policy::timeline_key_precedes((previous.1, previous.2), (key.1, key.2)))
        }) {
            tracing::error!("Post timeline returned out-of-order results");
            return Err("database_unavailable".into());
        }
        preceding = Some(key);
    }
    let (length, has_more) = api_policy::page_size(items.len());
    items.truncate(length);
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

fn parse_cursor(value: &str) -> Result<(OffsetDateTime, Uuid)> {
    let split = api_policy::cursor_split_index(value.as_bytes()).ok_or("invalid_cursor")?;
    let (date, id) = (&value[..split], &value[split + 1..]);
    Ok((
        OffsetDateTime::parse(date, &Rfc3339).map_err(|_| "invalid_cursor")?,
        id.parse().map_err(|_| "invalid_cursor")?,
    ))
}

pub async fn public_post(pool: &PgPool, id: Uuid) -> Result<Option<Post>> {
    Ok(store::public_post(pool, id)
        .await
        .map_err(db_error)?
        .filter(|post| api_policy::public_post_visible(post.hidden)))
}

pub async fn hidden_posts(pool: &PgPool, identity: &Identity) -> Result<Vec<Post>> {
    if !identity
        .has_role(pool, RestrictedOperation::DeletePost)
        .await
        .map_err(db_error)?
    {
        return Err("forbidden".into());
    }
    store::hidden_owned(pool, &identity.uid)
        .await
        .map_err(db_error)
}

pub async fn public_image(pool: &PgPool, id: Uuid, variant: &str) -> Result<Option<Vec<u8>>> {
    let Some(thumbnail) = api_policy::image_variant(variant) else {
        return Ok(None);
    };
    Ok(store::public_image(pool, id, thumbnail)
        .await
        .map_err(db_error)?
        .and_then(|(image, hidden)| api_policy::public_post_visible(hidden).then_some(image)))
}

pub async fn delete_post(pool: &PgPool, identity: &Identity, id: Uuid) -> Result<bool> {
    let mut tx = pool.begin().await.map_err(db_error)?;
    identity
        .lock_role(&mut tx, RestrictedOperation::DeletePost)
        .await?;
    let Some((owner, hidden)) = store::lock_owner(&mut tx, id, &identity.uid, true)
        .await
        .map_err(db_error)?
    else {
        return Ok(false);
    };
    if !api_policy::owner_can_change_post(&identity.uid, &owner, hidden, true) {
        return Ok(false);
    }
    store::delete_owned(&mut tx, id, &identity.uid)
        .await
        .map_err(db_error)?;
    commit(tx, "delete_post").await?;
    Ok(true)
}

pub async fn set_post_tags(
    pool: &PgPool,
    identity: &Identity,
    id: Uuid,
    tags: Vec<Uuid>,
) -> Result<bool> {
    let mut tx = pool.begin().await.map_err(db_error)?;
    identity
        .lock_role(&mut tx, RestrictedOperation::SetPostTags)
        .await?;
    let Some((owner, hidden)) = store::lock_owner(&mut tx, id, &identity.uid, false)
        .await
        .map_err(db_error)?
    else {
        return Ok(false);
    };
    if !api_policy::owner_can_change_post(&identity.uid, &owner, hidden, false) {
        return Ok(false);
    }
    let tags = normalize_tags(&tags).ok_or("invalid_tags")?;
    let inserted = store::replace_tags(&mut tx, id, &tags)
        .await
        .map_err(db_error)?;
    if !api_policy::all_tags_persisted(tags.len(), inserted) {
        return Err("invalid_tags".into());
    }
    commit(tx, "set_post_tags").await?;
    Ok(true)
}

fn normalize_tags(tags: &[Uuid]) -> Option<Vec<Uuid>> {
    let raw: Vec<u128> = tags.iter().map(Uuid::as_u128).collect();
    Some(
        api_policy::normalize_tag_ids(&raw)?
            .into_iter()
            .map(Uuid::from_u128)
            .collect(),
    )
}

pub enum CreateError {
    Forbidden,
    Limit,
    Tags,
    Database(sqlx::Error),
    /// Already logged where the commit failed.
    Commit,
}

impl From<sqlx::Error> for CreateError {
    fn from(error: sqlx::Error) -> Self {
        Self::Database(error)
    }
}

pub fn validate(
    body: &str,
    language: &str,
    alts: &[String],
) -> std::result::Result<(), &'static str> {
    let body_metrics = bounded_metrics(body, api_policy::MAX_POST_BODY_BYTES);
    let alt_metrics: Vec<_> = alts
        .iter()
        .map(|alt| bounded_metrics(alt, api_policy::MAX_ALT_BYTES))
        .collect();
    match api_policy::validate_post_content(
        body.trim().is_empty(),
        body_metrics,
        language,
        &alt_metrics,
    ) {
        PostContentCheck::Valid => Ok(()),
        PostContentCheck::InvalidBody => Err("invalid_body"),
        PostContentCheck::InvalidLanguage => Err("invalid_language"),
        PostContentCheck::InvalidAlt => Err("invalid_alt"),
    }
}

pub async fn create(
    pool: &PgPool,
    identity: &Identity,
    body: &str,
    language: &str,
    images: Vec<(String, StoredImage)>,
    tags: Vec<Uuid>,
) -> std::result::Result<Uuid, CreateError> {
    let mut tx = pool.begin().await?;
    if !identity
        .holds_locked_role(&mut tx, RestrictedOperation::PublishPost)
        .await?
    {
        return Err(CreateError::Forbidden);
    }

    // The unique key serializes the first reservation. Later reservations use
    // the locked counter. The transaction rolls back the slot on any failure.
    let limit = store::daily_limit(&mut tx).await?;
    let first = api_policy::next_daily_count(0, limit).ok_or(CreateError::Limit)?;
    if !store::insert_first_slot(&mut tx, &identity.uid, first).await? {
        let count = store::lock_daily_count(&mut tx, &identity.uid).await?;
        let next = api_policy::next_daily_count(count, limit).ok_or(CreateError::Limit)?;
        store::set_daily_count(&mut tx, &identity.uid, next).await?;
    }

    let id = Uuid::new_v4();
    store::insert_post(&mut tx, id, &identity.uid, body, language).await?;
    for (position, (alt, image)) in images.into_iter().enumerate() {
        store::insert_image(&mut tx, id, position as i16, &alt, image).await?;
    }
    let tags = normalize_tags(&tags).ok_or(CreateError::Tags)?;
    let inserted = store::insert_tags(&mut tx, id, &tags).await?;
    if !api_policy::all_tags_persisted(tags.len(), inserted) {
        return Err(CreateError::Tags);
    }
    commit(tx, "create_post")
        .await
        .map_err(|_| CreateError::Commit)?;
    Ok(id)
}
