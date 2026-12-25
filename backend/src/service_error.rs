#[derive(Debug)]
pub struct ServiceError(pub &'static str);

impl From<&'static str> for ServiceError {
    fn from(code: &'static str) -> Self {
        Self(code)
    }
}

pub type Result<T> = std::result::Result<T, ServiceError>;

pub fn db_error(error: sqlx::Error) -> ServiceError {
    tracing::error!(%error, "Database operation failed");
    ServiceError("database_unavailable")
}
