use axum::http::{HeaderMap, header};

use crate::App;

#[derive(Clone)]
pub struct Operator(pub String);

pub async fn operator(app: &App, headers: &HeaderMap) -> Option<Operator> {
    let token = headers
        .get(header::AUTHORIZATION)?
        .to_str()
        .ok()?
        .strip_prefix("Bearer ")?;
    let uid = app.auth.uid(token).await?;
    let allowed = sqlx::query_scalar::<_, bool>(
        "SELECT EXISTS (SELECT 1 FROM operators WHERE firebase_uid = $1 AND enabled)",
    )
    .bind(&uid)
    .fetch_one(&app.pool)
    .await
    .inspect_err(|error| tracing::error!(%error, "Operator lookup failed"))
    .ok()?;
    allowed.then_some(Operator(uid))
}
