use sqlx::{PgConnection, PgPool};
use time::Date;
use uuid::Uuid;

use crate::models::{PendingTranslation, Translation};

pub async fn public(pool: &PgPool, id: Uuid) -> sqlx::Result<Vec<Translation>> {
    sqlx::query_as(
        "SELECT t.language, t.status, t.body, t.alts, t.machine
         FROM translations t JOIN posts p ON p.id = t.post_id
         WHERE p.id = $1 AND p.hidden_at IS NULL ORDER BY t.language",
    )
    .bind(id)
    .fetch_all(pool)
    .await
}

pub async fn pending(pool: &PgPool) -> sqlx::Result<Vec<PendingTranslation>> {
    sqlx::query_as(
        "SELECT p.id AS post_id, p.body, p.language AS original_language, t.language,
                ARRAY(SELECT alt FROM post_images WHERE post_id = p.id ORDER BY position) AS alts
         FROM translations t JOIN posts p ON p.id = t.post_id
         WHERE t.status = 'pending' AND p.hidden_at IS NULL
         ORDER BY t.requested_at, t.post_id, t.language LIMIT 20",
    )
    .fetch_all(pool)
    .await
}

pub async fn status(
    connection: &mut PgConnection,
    post: Uuid,
    language: &str,
) -> sqlx::Result<Option<String>> {
    sqlx::query_scalar("SELECT status FROM translations WHERE post_id = $1 AND language = $2")
        .bind(post)
        .bind(language)
        .fetch_optional(connection)
        .await
}

pub async fn lock_intake(connection: &mut PgConnection) -> sqlx::Result<()> {
    sqlx::query("SELECT pg_advisory_xact_lock(782341, 3)")
        .execute(connection)
        .await?;
    Ok(())
}

pub async fn limits(
    connection: &mut PgConnection,
    uid: &str,
) -> sqlx::Result<(Date, i32, i32, i64, i64, i64, i64)> {
    sqlx::query_as(
        "SELECT today, daily_translation_limit, COALESCE(d.count, 0),
                pending_translation_limit::bigint,
                (SELECT count(*) FROM translations t JOIN posts p ON p.id = t.post_id
                 WHERE t.status = 'pending' AND p.hidden_at IS NULL),
                member_pending_translation_limit::bigint,
                (SELECT count(*) FROM translations t JOIN posts p ON p.id = t.post_id
                 WHERE t.status = 'pending' AND p.hidden_at IS NULL AND t.requester_uid = $1)
         FROM site_settings CROSS JOIN (SELECT (clock_timestamp() AT TIME ZONE 'UTC')::date AS today) AS utc
         LEFT JOIN daily_translations d ON d.day = today AND d.member_uid = $1 WHERE id",
    ).bind(uid).fetch_one(connection).await
}

pub async fn request(
    connection: &mut PgConnection,
    post: Uuid,
    language: &str,
    uid: &str,
    day: Date,
    count: i32,
) -> sqlx::Result<()> {
    sqlx::query(
        "INSERT INTO daily_translations (member_uid, day, count) VALUES ($1, $2, $3)
         ON CONFLICT (member_uid, day) DO UPDATE SET count = EXCLUDED.count",
    )
    .bind(uid)
    .bind(day)
    .bind(count)
    .execute(&mut *connection)
    .await?;
    sqlx::query(
        "INSERT INTO translations (post_id, language, requester_uid) VALUES ($1, $2, $3)
         ON CONFLICT (post_id, language) DO UPDATE SET status = 'pending', requested_at = now(),
             requester_uid = EXCLUDED.requester_uid
         WHERE translations.status = 'failed'",
    )
    .bind(post)
    .bind(language)
    .bind(uid)
    .execute(connection)
    .await?;
    Ok(())
}

pub async fn source_alts(connection: &mut PgConnection, id: Uuid) -> sqlx::Result<Vec<String>> {
    sqlx::query_scalar("SELECT alt FROM post_images WHERE post_id = $1 ORDER BY position")
        .bind(id)
        .fetch_all(connection)
        .await
}

pub async fn finish(
    connection: &mut PgConnection,
    id: Uuid,
    language: &str,
    content: Option<(&str, &[String], bool)>,
) -> sqlx::Result<bool> {
    let (status, body, alts, machine) = match content {
        Some((body, alts, machine)) => ("published", Some(body), Some(alts), Some(machine)),
        None => ("failed", None, None, None),
    };
    let result = sqlx::query(
        "UPDATE translations SET status = $3, body = $4, alts = $5, machine = $6, requester_uid = NULL
         WHERE post_id = $1 AND language = $2 AND status = 'pending'",
    )
    .bind(id)
    .bind(language)
    .bind(status)
    .bind(body)
    .bind(alts)
    .bind(machine)
    .execute(connection)
    .await?;
    Ok(result.rows_affected() == 1)
}
