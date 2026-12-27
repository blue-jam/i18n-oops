use sqlx::{Postgres, Transaction};

use crate::service_error::{Result, ServiceError};

/// Commits and logs the outcome either way. Callers do not log the failure again.
pub async fn commit(tx: Transaction<'_, Postgres>, operation: &'static str) -> Result<()> {
    match tx.commit().await {
        Ok(()) => {
            tracing::info!(operation, "Committed transaction");
            Ok(())
        }
        Err(error) => {
            tracing::error!(%error, operation, "Could not commit transaction");
            Err(ServiceError("database_unavailable"))
        }
    }
}
