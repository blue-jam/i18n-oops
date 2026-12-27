use sqlx::{PgConnection, PgPool};

use crate::models::Profile;

pub async fn role(pool: &PgPool, uid: &str) -> sqlx::Result<Option<(String, bool)>> {
    sqlx::query_as("SELECT kind, enabled FROM identities WHERE firebase_uid = $1")
        .bind(uid)
        .fetch_optional(pool)
        .await
}

pub async fn lock_role(
    connection: &mut PgConnection,
    uid: &str,
    kind: &str,
) -> sqlx::Result<Option<(String, bool)>> {
    sqlx::query_as(
        "SELECT kind, enabled FROM identities WHERE firebase_uid = $1 AND kind = $2 AND enabled FOR SHARE",
    )
    .bind(uid)
    .bind(kind)
    .fetch_optional(connection)
    .await
}

pub async fn lock_account_changes(connection: &mut PgConnection, uid: &str) -> sqlx::Result<()> {
    sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended($1, 0))")
        .bind(uid)
        .execute(connection)
        .await?;
    Ok(())
}

pub async fn registration_state(
    connection: &mut PgConnection,
    uid: &str,
) -> sqlx::Result<(bool, bool)> {
    sqlx::query_as(
        "SELECT EXISTS (SELECT 1 FROM identities WHERE firebase_uid = $1),
                EXISTS (SELECT 1 FROM account_withdrawals WHERE uid_digest = sha256(convert_to($1, 'UTF8')))",
    )
    .bind(uid)
    .fetch_one(connection)
    .await
}

pub async fn insert_member(connection: &mut PgConnection, uid: &str) -> sqlx::Result<bool> {
    let rows = sqlx::query(
        "INSERT INTO identities (firebase_uid, kind, enabled) VALUES ($1, 'member', true)
         ON CONFLICT DO NOTHING",
    )
    .bind(uid)
    .execute(connection)
    .await?
    .rows_affected();
    Ok(rows == 1)
}

pub async fn insert_profile(
    connection: &mut PgConnection,
    uid: &str,
    user_id: &str,
    display_name: &str,
) -> sqlx::Result<Option<Profile>> {
    sqlx::query_as(
        "INSERT INTO profiles (firebase_uid, user_id, display_name) VALUES ($1, $2, $3)
         ON CONFLICT (user_id) DO NOTHING RETURNING user_id, display_name",
    )
    .bind(uid)
    .bind(user_id)
    .bind(display_name)
    .fetch_optional(connection)
    .await
}

pub async fn profile_settings(
    pool: &PgPool,
    uid: &str,
) -> sqlx::Result<(String, String, Option<String>)> {
    sqlx::query_as(
        "SELECT user_id, display_name, default_language FROM profiles WHERE firebase_uid = $1",
    )
    .bind(uid)
    .fetch_one(pool)
    .await
}

pub async fn public_profile(pool: &PgPool, user_id: &str) -> sqlx::Result<Option<Profile>> {
    sqlx::query_as("SELECT user_id, display_name FROM profiles WHERE user_id = $1")
        .bind(user_id)
        .fetch_optional(pool)
        .await
}

pub async fn update_profile(
    connection: &mut PgConnection,
    uid: &str,
    display_name: &str,
    language: Option<&str>,
) -> sqlx::Result<Profile> {
    sqlx::query_as(
        "UPDATE profiles SET display_name = $2, default_language = $3 WHERE firebase_uid = $1
         RETURNING user_id, display_name",
    )
    .bind(uid)
    .bind(display_name)
    .bind(language)
    .fetch_one(connection)
    .await
}

pub async fn withdrawal_marker(
    connection: &mut PgConnection,
    uid: &str,
) -> sqlx::Result<Option<bool>> {
    sqlx::query_scalar(
        "SELECT firebase_deleted_at IS NOT NULL FROM account_withdrawals
         WHERE uid_digest = sha256(convert_to($1, 'UTF8'))",
    )
    .bind(uid)
    .fetch_optional(connection)
    .await
}

pub async fn lock_identity(
    connection: &mut PgConnection,
    uid: &str,
) -> sqlx::Result<Option<String>> {
    sqlx::query_scalar("SELECT kind FROM identities WHERE firebase_uid = $1 FOR UPDATE")
        .bind(uid)
        .fetch_optional(connection)
        .await
}

pub async fn delete_local_account(connection: &mut PgConnection, uid: &str) -> sqlx::Result<()> {
    for statement in [
        "DELETE FROM posts WHERE owner_uid = $1",
        "DELETE FROM daily_posts WHERE owner_uid = $1",
        "DELETE FROM identities WHERE firebase_uid = $1",
        "INSERT INTO account_withdrawals (uid_digest) VALUES (sha256(convert_to($1, 'UTF8')))",
    ] {
        sqlx::query(statement)
            .bind(uid)
            .execute(&mut *connection)
            .await?;
    }
    Ok(())
}

pub async fn finish_withdrawal(pool: &PgPool, uid: &str) -> sqlx::Result<u64> {
    let result = sqlx::query(
        "UPDATE account_withdrawals SET firebase_deleted_at = now()
         WHERE uid_digest = sha256(convert_to($1, 'UTF8')) AND firebase_deleted_at IS NULL",
    )
    .bind(uid)
    .execute(pool)
    .await?;
    Ok(result.rows_affected())
}
