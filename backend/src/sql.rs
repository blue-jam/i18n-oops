//! SQL shared by verified operations and the service layer.

use sqlx::{PgConnection, PgPool, Postgres, Transaction};
use uuid::Uuid;

/// Commits and logs the outcome either way. Callers do not log the failure again.
pub async fn commit(tx: Transaction<'_, Postgres>, operation: &'static str) -> sqlx::Result<()> {
    let result = tx.commit().await;
    match &result {
        Ok(()) => tracing::info!(operation, "Committed transaction"),
        Err(error) => tracing::error!(%error, operation, "Could not commit transaction"),
    }
    result
}

/// Returns the row, locked until commit, only when it is enabled and of the given kind.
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

/// Locks a post that is publicly visible and returns its language.
pub async fn lock_public_post(
    connection: &mut PgConnection,
    id: Uuid,
) -> sqlx::Result<Option<String>> {
    sqlx::query_scalar("SELECT language FROM posts WHERE id = $1 AND hidden_at IS NULL FOR UPDATE")
        .bind(id)
        .fetch_optional(connection)
        .await
}

/// Private to this crate, so a reaction can only be written through the verified operation.
pub(crate) async fn set_reaction(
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

pub async fn lock_account_changes(connection: &mut PgConnection, uid: &str) -> sqlx::Result<()> {
    sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended($1, 0))")
        .bind(uid)
        .execute(connection)
        .await?;
    Ok(())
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

pub(crate) async fn lock_identity(
    connection: &mut PgConnection,
    uid: &str,
) -> sqlx::Result<Option<String>> {
    sqlx::query_scalar("SELECT kind FROM identities WHERE firebase_uid = $1 FOR UPDATE")
        .bind(uid)
        .fetch_optional(connection)
        .await
}

pub(crate) async fn delete_local_account(
    connection: &mut PgConnection,
    uid: &str,
) -> sqlx::Result<()> {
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

pub(crate) async fn finish_withdrawal(pool: &PgPool, uid: &str) -> sqlx::Result<u64> {
    let result = sqlx::query(
        "UPDATE account_withdrawals SET firebase_deleted_at = now()
         WHERE uid_digest = sha256(convert_to($1, 'UTF8')) AND firebase_deleted_at IS NULL",
    )
    .bind(uid)
    .execute(pool)
    .await?;
    Ok(result.rows_affected())
}
