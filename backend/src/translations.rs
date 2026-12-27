use async_graphql::{InputObject, SimpleObject};
use sqlx::PgPool;
use uuid::Uuid;

use crate::{
    api_policy::{self, RestrictedOperation},
    identity::Identity,
    posts,
    service_error::{Result, db_error},
    store::{community::lock_public_post, translations as store},
    transaction::commit,
};

#[derive(SimpleObject, sqlx::FromRow)]
pub struct Translation {
    language: String,
    status: String,
    body: Option<String>,
    alts: Option<Vec<String>>,
    machine: Option<bool>,
}

#[derive(SimpleObject, sqlx::FromRow)]
pub struct PendingTranslation {
    post_id: Uuid,
    body: String,
    original_language: String,
    language: String,
    alts: Vec<String>,
}

#[derive(InputObject)]
pub struct TranslationText {
    body: String,
    alts: Vec<String>,
    machine: bool,
}

pub async fn public(pool: &PgPool, id: Uuid) -> Result<Vec<Translation>> {
    store::public(pool, id).await.map_err(db_error)
}

pub async fn pending(pool: &PgPool, identity: &Identity) -> Result<Vec<PendingTranslation>> {
    if !identity
        .has_role(pool, RestrictedOperation::ReviewTranslations)
        .await
        .map_err(db_error)?
    {
        return Err("forbidden".into());
    }
    store::pending(pool).await.map_err(db_error)
}

pub async fn request(pool: &PgPool, identity: &Identity, id: Uuid, language: &str) -> Result<bool> {
    let mut tx = pool.begin().await.map_err(db_error)?;
    identity
        .lock_role(&mut tx, RestrictedOperation::RequestTranslation)
        .await?;
    store::lock_intake(&mut tx).await.map_err(db_error)?;
    let Some(original) = lock_public_post(&mut tx, id).await.map_err(db_error)? else {
        return Ok(false);
    };
    if !api_policy::supported_language(language) || original == language {
        return Err("invalid_language".into());
    }
    let status = store::status(&mut tx, id, language)
        .await
        .map_err(db_error)?;
    if !api_policy::translation_needs_intake(api_policy::translation_state(status.as_deref())) {
        return Ok(true);
    }
    let (day, daily_limit, used, pending_limit, pending) = store::limits(&mut tx, &identity.uid)
        .await
        .map_err(db_error)?;
    let next = api_policy::next_daily_count(used, daily_limit).ok_or("translation_daily_limit")?;
    if !api_policy::translation_queue_has_room(pending, pending_limit) {
        return Err("translation_queue_full".into());
    }
    store::request(&mut tx, id, language, &identity.uid, day, next)
        .await
        .map_err(db_error)?;
    commit(tx, "request").await?;
    Ok(true)
}

pub async fn finish(
    pool: &PgPool,
    identity: &Identity,
    id: Uuid,
    language: &str,
    text: Option<TranslationText>,
) -> Result<bool> {
    let mut tx = pool.begin().await.map_err(db_error)?;
    identity
        .lock_role(&mut tx, RestrictedOperation::ReviewTranslations)
        .await?;
    if lock_public_post(&mut tx, id)
        .await
        .map_err(db_error)?
        .is_none()
    {
        return Ok(false);
    }
    let state = store::status(&mut tx, id, language)
        .await
        .map_err(db_error)?;
    if !api_policy::translation_can_finish(true, api_policy::translation_state(state.as_deref())) {
        return Ok(false);
    }
    let content = if let Some(ref text) = text {
        posts::validate(&text.body, language, &text.alts)?;
        let source = store::source_alts(&mut tx, id).await.map_err(db_error)?;
        if source.len() != text.alts.len()
            || source.iter().zip(&text.alts).any(|(original, translated)| {
                original.trim().is_empty() != translated.trim().is_empty()
            })
        {
            return Err("invalid_alt".into());
        }
        Some((text.body.trim(), text.alts.as_slice(), text.machine))
    } else {
        None
    };
    let updated = store::finish(&mut tx, id, language, content)
        .await
        .map_err(db_error)?;
    commit(tx, "finish").await?;
    Ok(updated)
}
