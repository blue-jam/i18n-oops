use sqlx::{PgPool, Postgres, Transaction};
use uuid::Uuid;

use crate::{
    api_policy::{self, RestrictedOperation},
    identity::Identity,
    input::short_text,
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
    if !hidden.is_some_and(api_policy::public_post_visible) {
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
    if !hidden.is_some_and(api_policy::public_post_visible)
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
    if !reviewed.is_some_and(|reviewed| api_policy::pending_review(reviewed, false)) {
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
    if !short_text(ja, 50, 256) || !short_text(en, 50, 256) {
        return Err("invalid_tag".into());
    }
    let tag = if let Some(id) = id {
        store::update_tag(&mut tx, id, ja, en)
            .await
            .map_err(tag_error)?
            .ok_or("invalid_tag")?
    } else {
        let count = store::lock_tag_catalog(&mut tx).await.map_err(db_error)?;
        if !api_policy::can_add_basic_tag(count) {
            return Err("tag_limit".into());
        }
        store::insert_tag(&mut tx, ja, en)
            .await
            .map_err(tag_error)?
    };
    tx.commit().await.map_err(db_error)?;
    Ok(tag)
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
    let (local, domain) = reply_to.split_once('@').unwrap_or(("", ""));
    if !api_policy::inquiry_address_allowed(
        reply_to.len(),
        !local.is_empty(),
        domain.contains('.'),
        domain.contains('@'),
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
    if !reviewed.is_some_and(|reviewed| api_policy::pending_review(reviewed, false)) {
        return Ok(false);
    }
    let changed = store::close_inquiry(&mut tx, id).await.map_err(db_error)?;
    tx.commit().await.map_err(db_error)?;
    Ok(changed)
}
