use i18n_oops_api::sql;
use sqlx::{Postgres, Transaction};

use crate::service_error::{Result, ServiceError};

/// Commits and logs the outcome either way. Callers do not log the failure again.
pub async fn commit(tx: Transaction<'_, Postgres>, operation: &'static str) -> Result<()> {
    sql::commit(tx, operation)
        .await
        .map_err(|_| ServiceError("database_unavailable"))
}
