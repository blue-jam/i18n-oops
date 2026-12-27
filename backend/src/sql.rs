//! SQL shared by verified operations and the service layer.

use sqlx::{PgConnection, Postgres, Transaction};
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
