use async_graphql::{Enum, SimpleObject};
use sqlx::PgPool;
use uuid::Uuid;

use crate::{
    api_policy::{self, RestrictedOperation},
    identity::Identity,
    input::short_text,
    moderation,
    service_error::{Result, db_error},
    store::community as store,
    transaction::commit,
};

#[derive(Clone, Copy, PartialEq, Eq, Enum)]
pub enum ReactionKind {
    Like,
    Relate,
    Learn,
}

impl ReactionKind {
    fn key(self) -> &'static str {
        match self {
            Self::Like => "like",
            Self::Relate => "relate",
            Self::Learn => "learn",
        }
    }
}

#[derive(SimpleObject, sqlx::FromRow)]
pub struct Reaction {
    kind: String,
    count: i64,
    selected: bool,
}

#[derive(Clone, Copy, PartialEq, Eq, Enum)]
pub enum TagCategory {
    Issue,
    Medium,
    Context,
    Region,
    Language,
}

impl TagCategory {
    fn key(self) -> &'static str {
        match self {
            Self::Issue => "issue",
            Self::Medium => "medium",
            Self::Context => "context",
            Self::Region => "region",
            Self::Language => "language",
        }
    }
}

#[derive(SimpleObject, sqlx::FromRow)]
pub struct TagRequest {
    id: Uuid,
    name: String,
    category: String,
    reason: String,
}

#[derive(async_graphql::OneofObject)]
pub enum TagDecision {
    Approve(TagNames),
    Merge(Uuid),
    Reject(bool),
}

#[derive(async_graphql::InputObject)]
pub struct TagNames {
    name_ja: String,
    name_en: String,
}

pub async fn reactions(
    pool: &PgPool,
    id: Uuid,
    identity: Option<&Identity>,
) -> Result<Vec<Reaction>> {
    store::reactions(pool, id, identity.map(|identity| identity.uid.as_str()))
        .await
        .map_err(db_error)
}

pub async fn react(
    pool: &PgPool,
    identity: &Identity,
    id: Uuid,
    kind: ReactionKind,
    selected: bool,
) -> Result<bool> {
    let mut tx = pool.begin().await.map_err(db_error)?;
    identity
        .lock_role(&mut tx, RestrictedOperation::React)
        .await?;
    if store::lock_public_post(&mut tx, id)
        .await
        .map_err(db_error)?
        .is_none()
    {
        return Ok(false);
    }
    store::set_reaction(&mut tx, id, &identity.uid, kind.key(), selected)
        .await
        .map_err(db_error)?;
    commit(tx, "react").await?;
    Ok(true)
}

pub async fn request_tag(
    pool: &PgPool,
    identity: &Identity,
    name: &str,
    category: TagCategory,
    reason: &str,
) -> Result<bool> {
    let mut tx = pool.begin().await.map_err(db_error)?;
    identity
        .lock_role(&mut tx, RestrictedOperation::RequestTag)
        .await?;
    let (name, reason) = (name.trim(), reason.trim());
    if name.is_empty()
        || reason.is_empty()
        || !short_text(name, 80, 256)
        || !short_text(reason, 1000, 4096)
    {
        return Err("invalid_tag_request".into());
    }
    let open = store::lock_open_tag_requests(&mut tx, &identity.uid)
        .await
        .map_err(db_error)?;
    if !api_policy::can_submit_tag_request(open) {
        return Err("tag_request_limit".into());
    }
    store::submit_tag(&mut tx, &identity.uid, name, category.key(), reason)
        .await
        .map_err(db_error)?;
    commit(tx, "request_tag").await?;
    Ok(true)
}

pub async fn tag_requests(pool: &PgPool, identity: &Identity) -> Result<Vec<TagRequest>> {
    if !identity
        .has_role(pool, RestrictedOperation::ReviewTags)
        .await
        .map_err(db_error)?
    {
        return Err("forbidden".into());
    }
    store::tag_requests(pool).await.map_err(db_error)
}

pub async fn review_tag(
    pool: &PgPool,
    identity: &Identity,
    id: Uuid,
    decision: TagDecision,
) -> Result<bool> {
    let mut tx = pool.begin().await.map_err(db_error)?;
    identity
        .lock_role(&mut tx, RestrictedOperation::ReviewTags)
        .await?;
    let Some(category) = store::lock_tag_request(&mut tx, id)
        .await
        .map_err(db_error)?
    else {
        return Ok(false);
    };
    let (resolution, tag) = match decision {
        TagDecision::Approve(names) => {
            let tag =
                moderation::insert_tag(&mut tx, &names.name_ja, &names.name_en, &category).await?;
            ("approved", Some(tag.id))
        }
        TagDecision::Merge(tag) => ("merged", Some(tag)),
        TagDecision::Reject(true) => ("rejected", None),
        TagDecision::Reject(false) => return Err("invalid_tag_request".into()),
    };
    if !store::resolve_tag(&mut tx, id, resolution, tag)
        .await
        .map_err(db_error)?
    {
        return Err("invalid_tag".into());
    }
    commit(tx, "review_tag").await?;
    Ok(true)
}
