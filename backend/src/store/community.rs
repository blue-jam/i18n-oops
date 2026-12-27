use sqlx::{PgConnection, PgPool};
use uuid::Uuid;

use crate::community::{Reaction, TagRequest};

pub async fn reactions(pool: &PgPool, id: Uuid, uid: Option<&str>) -> sqlx::Result<Vec<Reaction>> {
    sqlx::query_as(
        "SELECT kind, count(*) AS count, COALESCE(bool_or(member_uid = $2), false) AS selected
         FROM reactions JOIN posts p ON p.id = post_id
         WHERE post_id = $1 AND p.hidden_at IS NULL GROUP BY kind",
    )
    .bind(id)
    .bind(uid)
    .fetch_all(pool)
    .await
}

pub async fn lock_public_post(
    connection: &mut PgConnection,
    id: Uuid,
) -> sqlx::Result<Option<String>> {
    sqlx::query_scalar("SELECT language FROM posts WHERE id = $1 AND hidden_at IS NULL FOR UPDATE")
        .bind(id)
        .fetch_optional(connection)
        .await
}

pub async fn set_reaction(
    connection: &mut PgConnection,
    id: Uuid,
    uid: &str,
    kind: &str,
    selected: bool,
) -> sqlx::Result<()> {
    let statement = if selected {
        "INSERT INTO reactions (post_id, member_uid, kind) VALUES ($1, $2, $3) ON CONFLICT DO NOTHING"
    } else {
        "DELETE FROM reactions WHERE post_id = $1 AND member_uid = $2 AND kind = $3"
    };
    sqlx::query(statement)
        .bind(id)
        .bind(uid)
        .bind(kind)
        .execute(connection)
        .await?;
    Ok(())
}

/// Serializes one member's submissions until commit, then counts the open ones.
pub async fn lock_open_tag_requests(connection: &mut PgConnection, uid: &str) -> sqlx::Result<i64> {
    sqlx::query("SELECT pg_advisory_xact_lock(782342, hashtext($1))")
        .bind(uid)
        .execute(&mut *connection)
        .await?;
    sqlx::query_scalar(
        "SELECT count(*) FROM tag_requests WHERE member_uid = $1 AND resolved_at IS NULL",
    )
    .bind(uid)
    .fetch_one(connection)
    .await
}

pub async fn submit_tag(
    connection: &mut PgConnection,
    uid: &str,
    name: &str,
    category: &str,
    reason: &str,
) -> sqlx::Result<()> {
    sqlx::query(
        "INSERT INTO tag_requests (member_uid, name, category, reason) VALUES ($1, $2, $3, $4)",
    )
    .bind(uid)
    .bind(name)
    .bind(category)
    .bind(reason)
    .execute(connection)
    .await?;
    Ok(())
}

pub async fn tag_requests(pool: &PgPool) -> sqlx::Result<Vec<TagRequest>> {
    sqlx::query_as("SELECT id, name, category, reason FROM tag_requests WHERE resolved_at IS NULL ORDER BY created_at, id LIMIT 30")
        .fetch_all(pool).await
}

pub async fn lock_tag_request(
    connection: &mut PgConnection,
    id: Uuid,
) -> sqlx::Result<Option<String>> {
    sqlx::query_scalar(
        "SELECT category FROM tag_requests WHERE id = $1 AND resolved_at IS NULL FOR UPDATE",
    )
    .bind(id)
    .fetch_optional(connection)
    .await
}

pub async fn resolve_tag(
    connection: &mut PgConnection,
    id: Uuid,
    resolution: &str,
    tag: Option<Uuid>,
) -> sqlx::Result<bool> {
    let result = sqlx::query(
        "UPDATE tag_requests SET resolved_at = now(), resolution = $2, tag_id = $3
         WHERE id = $1 AND ($3::uuid IS NULL OR EXISTS (SELECT 1 FROM tags WHERE id = $3))",
    )
    .bind(id)
    .bind(resolution)
    .bind(tag)
    .execute(connection)
    .await?;
    Ok(result.rows_affected() == 1)
}
