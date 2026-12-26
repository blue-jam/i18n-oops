use sqlx::{PgPool, Postgres, Transaction};
use uuid::Uuid;

use crate::{
    api_policy::{self, RestrictedOperation, TagSaveDecision},
    identity::Identity,
    input::{bounded_metrics, short_text},
    models::{Inquiry, Report, Tag},
    service_error::{Result, db_error},
    store::moderation as store,
};

async fn admin(
    pool: &PgPool,
    identity: &Identity,
    operation: RestrictedOperation,
) -> Result<Transaction<'static, Postgres>> {
    let mut tx = pool.begin().await.map_err(db_error)?;
    identity.lock_role(&mut tx, operation).await?;
    Ok(tx)
}

pub async fn tags(pool: &PgPool) -> Result<Vec<Tag>> {
    store::tags(pool).await.map_err(db_error)
}

pub async fn reports(pool: &PgPool, identity: &Identity) -> Result<Vec<Report>> {
    let mut tx = admin(pool, identity, RestrictedOperation::ListReports).await?;
    let mut reports = store::reports(&mut tx).await.map_err(db_error)?;
    reports.retain(|report| api_policy::pending_review(report.reviewed, report.hidden));
    tx.commit().await.map_err(db_error)?;
    Ok(reports)
}

pub async fn inquiries(pool: &PgPool, identity: &Identity) -> Result<Vec<Inquiry>> {
    let mut tx = admin(pool, identity, RestrictedOperation::ListInquiries).await?;
    let mut inquiries = store::inquiries(&mut tx).await.map_err(db_error)?;
    inquiries.retain(|inquiry| api_policy::pending_review(inquiry.reviewed, false));
    tx.commit().await.map_err(db_error)?;
    Ok(inquiries)
}

pub async fn report_post(
    pool: &PgPool,
    identity: &Identity,
    id: Uuid,
    reason: &str,
) -> Result<bool> {
    let reason = reason.trim();
    if !short_text(reason, 500, 4096) {
        return Err("invalid_report".into());
    }
    let mut tx = pool.begin().await.map_err(db_error)?;
    identity
        .lock_role(&mut tx, RestrictedOperation::ReportPost)
        .await?;
    let hidden = store::lock_visible_post(&mut tx, id)
        .await
        .map_err(db_error)?;
    if !api_policy::can_moderate_visible_post(hidden) {
        return Ok(false);
    }
    store::insert_report(&mut tx, id, &identity.uid, reason)
        .await
        .map_err(db_error)?;
    tx.commit().await.map_err(db_error)?;
    Ok(true)
}

pub async fn hide_post(pool: &PgPool, identity: &Identity, id: Uuid) -> Result<bool> {
    let mut tx = admin(pool, identity, RestrictedOperation::HidePost).await?;
    let hidden = store::lock_post_for_moderation(&mut tx, id)
        .await
        .map_err(db_error)?;
    if !api_policy::can_moderate_visible_post(hidden)
        || !store::hide_post(&mut tx, id).await.map_err(db_error)?
    {
        return Ok(false);
    }
    store::log_action(&mut tx, &identity.uid, id, "hide")
        .await
        .map_err(db_error)?;
    store::close_post_reports(&mut tx, id)
        .await
        .map_err(db_error)?;
    tx.commit().await.map_err(db_error)?;
    Ok(true)
}

pub async fn dismiss_report(pool: &PgPool, identity: &Identity, id: Uuid) -> Result<bool> {
    let mut tx = admin(pool, identity, RestrictedOperation::DismissReport).await?;
    let reviewed = store::lock_report(&mut tx, id).await.map_err(db_error)?;
    if !api_policy::can_complete_review(reviewed) {
        return Ok(false);
    }
    let Some(post) = store::close_report(&mut tx, id).await.map_err(db_error)? else {
        return Ok(false);
    };
    store::log_action(&mut tx, &identity.uid, post, "dismiss_report")
        .await
        .map_err(db_error)?;
    tx.commit().await.map_err(db_error)?;
    Ok(true)
}

pub async fn save_tag(
    pool: &PgPool,
    identity: &Identity,
    id: Option<Uuid>,
    name_ja: &str,
    name_en: &str,
) -> Result<Tag> {
    let mut tx = admin(pool, identity, RestrictedOperation::SaveTag).await?;
    let (ja, en) = (name_ja.trim(), name_en.trim());
    let (ja_metrics, en_metrics) = (bounded_metrics(ja, 256), bounded_metrics(en, 256));
    let tag = if let Some(id) = id {
        match api_policy::decide_tag_save(true, None, ja_metrics, en_metrics) {
            TagSaveDecision::Update => store::update_tag(&mut tx, id, ja, en)
                .await
                .map_err(tag_error)?
                .ok_or("invalid_tag")?,
            TagSaveDecision::InvalidTag | TagSaveDecision::Insert | TagSaveDecision::TagLimit => {
                return Err("invalid_tag".into());
            }
        }
    } else {
        insert_tag(&mut tx, ja, en, "issue").await?
    };
    tx.commit().await.map_err(db_error)?;
    Ok(tag)
}

pub(crate) async fn insert_tag(
    connection: &mut sqlx::PgConnection,
    ja: &str,
    en: &str,
    category: &str,
) -> Result<Tag> {
    let (ja, en) = (ja.trim(), en.trim());
    let (ja_metrics, en_metrics) = (bounded_metrics(ja, 256), bounded_metrics(en, 256));
    if api_policy::decide_tag_save(false, Some(0), ja_metrics, en_metrics)
        == TagSaveDecision::InvalidTag
    {
        return Err("invalid_tag".into());
    }
    let count = store::lock_tag_catalog(connection)
        .await
        .map_err(db_error)?;
    match api_policy::decide_tag_save(false, Some(count), ja_metrics, en_metrics) {
        TagSaveDecision::Insert => store::insert_tag(connection, ja, en, category)
            .await
            .map_err(tag_error),
        TagSaveDecision::TagLimit => Err("tag_limit".into()),
        _ => Err("invalid_tag".into()),
    }
}

fn tag_error(error: sqlx::Error) -> crate::service_error::ServiceError {
    if error
        .as_database_error()
        .is_some_and(|error| error.is_unique_violation())
    {
        "tag_exists".into()
    } else {
        db_error(error)
    }
}

pub async fn send_inquiry(pool: &PgPool, reply_to: &str, body: &str) -> Result<bool> {
    let (reply_to, body) = (reply_to.trim(), body.trim());
    if !api_policy::valid_inquiry_address(
        reply_to.as_bytes(),
        reply_to
            .chars()
            .any(|c| c.is_whitespace() || c.is_control()),
    ) || !short_text(body, 2000, 8192)
    {
        return Err("invalid_inquiry".into());
    }
    let mut tx = pool.begin().await.map_err(db_error)?;
    let (checked_at, count) = store::lock_inquiry_intake(&mut tx)
        .await
        .map_err(db_error)?;
    if !api_policy::can_accept_inquiry(count) {
        return Err("inquiry_limit".into());
    }
    store::insert_inquiry(&mut tx, reply_to, body, checked_at)
        .await
        .map_err(db_error)?;
    tx.commit().await.map_err(db_error)?;
    Ok(true)
}

pub async fn close_inquiry(pool: &PgPool, identity: &Identity, id: Uuid) -> Result<bool> {
    let mut tx = admin(pool, identity, RestrictedOperation::CloseInquiry).await?;
    let reviewed = store::lock_inquiry(&mut tx, id).await.map_err(db_error)?;
    if !api_policy::can_complete_review(reviewed) {
        return Ok(false);
    }
    let changed = store::close_inquiry(&mut tx, id).await.map_err(db_error)?;
    tx.commit().await.map_err(db_error)?;
    Ok(changed)
}
