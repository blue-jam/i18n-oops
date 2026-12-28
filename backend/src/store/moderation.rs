use sqlx::{PgConnection, PgPool};
use time::{Date, OffsetDateTime};
use uuid::Uuid;

use crate::models::{Inquiry, Report, Tag};

pub async fn tags(pool: &PgPool) -> sqlx::Result<Vec<Tag>> {
    sqlx::query_as("SELECT id, name_ja, name_en, category FROM tags ORDER BY name_en LIMIT 100")
        .fetch_all(pool)
        .await
}

pub async fn reports(connection: &mut PgConnection) -> sqlx::Result<Vec<Report>> {
    sqlx::query_as(
        "SELECT r.id, r.post_id, p.body AS post_body, r.reason, r.created_at, r.reviewed_at IS NOT NULL AS reviewed,
                 p.hidden_at IS NOT NULL AS hidden FROM reports r
         JOIN posts p ON r.post_id = p.id WHERE r.reviewed_at IS NULL AND p.hidden_at IS NULL
         ORDER BY r.created_at, r.id LIMIT 30",
    )
    .fetch_all(connection)
    .await
}

pub async fn inquiries(connection: &mut PgConnection) -> sqlx::Result<Vec<Inquiry>> {
    sqlx::query_as(
        "SELECT id, reply_to, body, created_at, reviewed_at IS NOT NULL AS reviewed FROM inquiries WHERE reviewed_at IS NULL
         ORDER BY created_at, id LIMIT 30",
    )
    .fetch_all(connection)
    .await
}

pub async fn lock_visible_post(
    connection: &mut PgConnection,
    post: Uuid,
) -> sqlx::Result<Option<bool>> {
    sqlx::query_scalar(
        "SELECT hidden_at IS NOT NULL FROM posts WHERE id = $1 AND hidden_at IS NULL FOR SHARE",
    )
    .bind(post)
    .fetch_optional(connection)
    .await
}

pub async fn lock_post_for_moderation(
    connection: &mut PgConnection,
    post: Uuid,
) -> sqlx::Result<Option<bool>> {
    sqlx::query_scalar("SELECT hidden_at IS NOT NULL FROM posts WHERE id = $1 FOR UPDATE")
        .bind(post)
        .fetch_optional(connection)
        .await
}

pub async fn report_usage(
    connection: &mut PgConnection,
    post: Uuid,
    reporter: &str,
) -> sqlx::Result<(Date, bool, i32, i32)> {
    sqlx::query("SELECT pg_advisory_xact_lock(782341, 4)")
        .execute(&mut *connection)
        .await?;
    sqlx::query_as(
        "SELECT today,
                EXISTS (SELECT 1 FROM reports WHERE post_id = $1 AND reporter_uid = $2),
                COALESCE(d.count, 0), daily_report_limit
         FROM site_settings CROSS JOIN (SELECT (clock_timestamp() AT TIME ZONE 'UTC')::date AS today) AS utc
         LEFT JOIN daily_reports d ON d.day = today AND d.member_uid = $2 WHERE id",
    )
    .bind(post)
    .bind(reporter)
    .fetch_one(connection)
    .await
}

pub async fn record_report(
    connection: &mut PgConnection,
    post: Uuid,
    reporter: &str,
    reason: &str,
    day: Date,
    count: i32,
) -> sqlx::Result<()> {
    sqlx::query("INSERT INTO reports (post_id, reporter_uid, reason) VALUES ($1, $2, $3)")
        .bind(post)
        .bind(reporter)
        .bind(reason)
        .execute(&mut *connection)
        .await?;
    sqlx::query(
        "INSERT INTO daily_reports (member_uid, day, count) VALUES ($1, $2, $3)
         ON CONFLICT (member_uid, day) DO UPDATE SET count = EXCLUDED.count",
    )
    .bind(reporter)
    .bind(day)
    .bind(count)
    .execute(connection)
    .await?;
    Ok(())
}

pub async fn hide_post(connection: &mut PgConnection, id: Uuid) -> sqlx::Result<bool> {
    let result =
        sqlx::query("UPDATE posts SET hidden_at = now() WHERE id = $1 AND hidden_at IS NULL")
            .bind(id)
            .execute(connection)
            .await?;
    Ok(result.rows_affected() == 1)
}

pub async fn close_post_reports(connection: &mut PgConnection, id: Uuid) -> sqlx::Result<()> {
    sqlx::query(
        "UPDATE reports SET reviewed_at = now() WHERE post_id = $1 AND reviewed_at IS NULL",
    )
    .bind(id)
    .execute(connection)
    .await?;
    Ok(())
}

pub async fn lock_report(connection: &mut PgConnection, id: Uuid) -> sqlx::Result<Option<bool>> {
    sqlx::query_scalar("SELECT reviewed_at IS NOT NULL FROM reports WHERE id = $1 FOR UPDATE")
        .bind(id)
        .fetch_optional(connection)
        .await
}

pub async fn close_report(connection: &mut PgConnection, id: Uuid) -> sqlx::Result<Option<Uuid>> {
    sqlx::query_scalar(
        "UPDATE reports SET reviewed_at = now() WHERE id = $1 AND reviewed_at IS NULL RETURNING post_id",
    )
    .bind(id)
    .fetch_optional(connection)
    .await
}

pub async fn log_action(
    connection: &mut PgConnection,
    uid: &str,
    post: Uuid,
    action: &str,
) -> sqlx::Result<()> {
    sqlx::query("INSERT INTO moderation_actions (actor_uid, post_id, action) VALUES ($1, $2, $3)")
        .bind(uid)
        .bind(post)
        .bind(action)
        .execute(connection)
        .await?;
    Ok(())
}

pub async fn update_tag(
    connection: &mut PgConnection,
    id: Uuid,
    ja: &str,
    en: &str,
) -> sqlx::Result<Option<Tag>> {
    sqlx::query_as(
        "UPDATE tags SET name_ja = $2, name_en = $3 WHERE id = $1 RETURNING id, name_ja, name_en, category",
    )
    .bind(id)
    .bind(ja)
    .bind(en)
    .fetch_optional(connection)
    .await
}

pub async fn lock_tag_catalog(connection: &mut PgConnection) -> sqlx::Result<i64> {
    sqlx::query("SELECT pg_advisory_xact_lock(782341, 1)")
        .execute(&mut *connection)
        .await?;
    sqlx::query_scalar("SELECT count(*) FROM tags")
        .fetch_one(connection)
        .await
}

pub async fn insert_tag(
    connection: &mut PgConnection,
    ja: &str,
    en: &str,
    category: &str,
) -> sqlx::Result<Tag> {
    sqlx::query_as(
        "INSERT INTO tags (name_ja, name_en, category) VALUES ($1, $2, $3) RETURNING id, name_ja, name_en, category",
    )
    .bind(ja)
    .bind(en)
    .bind(category)
    .fetch_one(connection)
    .await
}

pub async fn lock_inquiry_intake(
    connection: &mut PgConnection,
) -> sqlx::Result<(OffsetDateTime, i64)> {
    sqlx::query("SELECT pg_advisory_xact_lock(782341, 2)")
        .execute(&mut *connection)
        .await?;
    sqlx::query_as(
        "SELECT checked_at, (SELECT count(*) FROM inquiries WHERE created_at >= checked_at - interval '1 hour')
         FROM (SELECT clock_timestamp() AS checked_at) AS intake",
    )
    .fetch_one(connection)
    .await
}

pub async fn insert_inquiry(
    connection: &mut PgConnection,
    reply_to: &str,
    body: &str,
    checked_at: OffsetDateTime,
) -> sqlx::Result<()> {
    sqlx::query("INSERT INTO inquiries (reply_to, body, created_at) VALUES ($1, $2, $3)")
        .bind(reply_to)
        .bind(body)
        .bind(checked_at)
        .execute(connection)
        .await?;
    Ok(())
}

pub async fn lock_inquiry(connection: &mut PgConnection, id: Uuid) -> sqlx::Result<Option<bool>> {
    sqlx::query_scalar("SELECT reviewed_at IS NOT NULL FROM inquiries WHERE id = $1 FOR UPDATE")
        .bind(id)
        .fetch_optional(connection)
        .await
}

pub async fn close_inquiry(connection: &mut PgConnection, id: Uuid) -> sqlx::Result<bool> {
    let result = sqlx::query(
        "UPDATE inquiries SET reviewed_at = now() WHERE id = $1 AND reviewed_at IS NULL",
    )
    .bind(id)
    .execute(connection)
    .await?;
    Ok(result.rows_affected() == 1)
}

pub async fn expire_records(pool: PgPool) {
    let mut interval = tokio::time::interval(std::time::Duration::from_secs(3600));
    loop {
        interval.tick().await;
        for query in [
            "DELETE FROM reports WHERE created_at < now() - interval '1 year'",
            "DELETE FROM moderation_actions WHERE created_at < now() - interval '1 year'",
            "DELETE FROM inquiries WHERE created_at < now() - interval '1 year'",
            "DELETE FROM daily_reports WHERE day < (now() AT TIME ZONE 'UTC')::date - 30",
            "DELETE FROM daily_translations WHERE day < (now() AT TIME ZONE 'UTC')::date - 30",
            "DELETE FROM tag_requests WHERE resolved_at < now() - interval '1 year'",
            "DELETE FROM daily_posts WHERE day < (now() AT TIME ZONE 'UTC')::date - 30",
            "DELETE FROM account_withdrawals WHERE firebase_deleted_at < now() - interval '30 days'",
        ] {
            match sqlx::query(query).execute(&pool).await {
                Ok(result) => tracing::info!(
                    query,
                    deleted = result.rows_affected(),
                    "Committed retention cleanup"
                ),
                Err(error) => tracing::error!(%error, query, "Could not commit retention cleanup"),
            }
        }
    }
}
