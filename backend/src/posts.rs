use sqlx::PgPool;
use time::{OffsetDateTime, format_description::well_known::Rfc3339};
use unicode_segmentation::UnicodeSegmentation;
use uuid::Uuid;

use crate::{
    api_policy::{self, RestrictedOperation},
    identity::Identity,
    images::StoredImage,
    models::{Post, PostPage},
    service_error::{Result, db_error},
    store::posts as store,
};

pub const MAX_TAGS: usize = 10;

pub async fn list(pool: &PgPool, after: Option<&str>, author: Option<&str>) -> Result<PostPage> {
    let before = after.map(parse_cursor).transpose()?;
    let author = author.map(str::to_ascii_lowercase);
    let mut items = store::list(pool, before, author.as_deref())
        .await
        .map_err(db_error)?;
    items.retain(|item| {
        api_policy::listed_post_visible(
            item.hidden,
            author.as_deref(),
            item.author.as_ref().map(|author| author.user_id.as_str()),
        )
    });
    let (length, has_more) = api_policy::page_size(items.len());
    items.truncate(length);
    let next_cursor = items.last().filter(|_| has_more).map(|item| {
        format!(
            "{}|{}",
            item.created_at
                .format(&Rfc3339)
                .expect("Post creation dates fit RFC 3339"),
            item.id
        )
    });
    Ok(PostPage { items, next_cursor })
}

fn parse_cursor(value: &str) -> Result<(OffsetDateTime, Uuid)> {
    let (date, id) = value.split_once('|').ok_or("invalid_cursor")?;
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
    tx.commit().await.map_err(db_error)?;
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
    let tags = normalize_tags(tags).ok_or("invalid_tags")?;
    let inserted = store::replace_tags(&mut tx, id, &tags)
        .await
        .map_err(db_error)?;
    if inserted != tags.len() as u64 {
        return Err("invalid_tags".into());
    }
    tx.commit().await.map_err(db_error)?;
    Ok(true)
}

fn normalize_tags(mut tags: Vec<Uuid>) -> Option<Vec<Uuid>> {
    if !api_policy::tag_selection_allowed(tags.len()) {
        return None;
    }
    tags.sort_unstable();
    tags.dedup();
    Some(tags)
}

pub enum CreateError {
    Forbidden,
    Limit,
    Tags,
    Database(sqlx::Error),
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
    if body.trim().is_empty()
        || body.len() > 16_384
        || !api_policy::text_within_limits(
            body.len(),
            body.graphemes(true).count(),
            false,
            false,
            16_384,
            1000,
        )
    {
        return Err("invalid_body");
    }
    if !api_policy::supported_language(language) {
        return Err("invalid_language");
    }
    if body.contains('\0') {
        return Err("invalid_body");
    }
    if alts.iter().any(|alt| {
        alt.len() > 4096
            || !api_policy::text_within_limits(
                alt.len(),
                alt.graphemes(true).count(),
                alt.contains('\0'),
                true,
                4096,
                500,
            )
    }) {
        return Err("invalid_alt");
    }
    Ok(())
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
    let tags = normalize_tags(tags).ok_or(CreateError::Tags)?;
    let inserted = store::insert_tags(&mut tx, id, &tags).await?;
    if inserted != tags.len() as u64 {
        return Err(CreateError::Tags);
    }
    tx.commit().await?;
    Ok(id)
}
