mod auth;
mod identity;
mod images;
mod posts;

use std::{collections::HashMap, net::SocketAddr, sync::Arc};

use anyhow::Context as _;
use async_graphql::{EmptySubscription, Schema};
use axum::{
    Json, Router,
    extract::{DefaultBodyLimit, Multipart, Path, State},
    http::{HeaderMap, StatusCode, header},
    response::{IntoResponse, Response},
    routing::{get, post},
};
use serde::Serialize;
use sqlx::{PgPool, postgres::PgPoolOptions};
use tokio::sync::Semaphore;
use uuid::Uuid;

type ApiSchema = Schema<posts::Query, posts::Mutation, EmptySubscription>;

#[derive(Clone)]
pub struct App {
    pool: PgPool,
    auth: Arc<auth::Auth>,
    uploads: Arc<Semaphore>,
}

#[derive(Clone)]
struct Server {
    app: App,
    schema: ApiSchema,
}

fn schema() -> async_graphql::SchemaBuilder<posts::Query, posts::Mutation, EmptySubscription> {
    Schema::build(posts::Query, posts::Mutation, EmptySubscription)
        .limit_depth(8)
        .limit_complexity(200)
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    if std::env::args().nth(1).as_deref() == Some("--schema") {
        print!("{}", schema().finish().sdl());
        return Ok(());
    }

    dotenvy::dotenv().ok();
    tracing_subscriber::fmt::init();
    let addr: SocketAddr = std::env::var("BIND_ADDR")
        .unwrap_or_else(|_| "127.0.0.1:4000".into())
        .parse()
        .context("Invalid BIND_ADDR")?;
    let pool = PgPoolOptions::new()
        .max_connections(8)
        .connect(&std::env::var("DATABASE_URL").context("DATABASE_URL is required")?)
        .await?;
    sqlx::migrate!().run(&pool).await?;

    let auth = auth::Auth::new(std::env::var("FIREBASE_PROJECT_ID").unwrap_or_default())?;
    #[cfg(debug_assertions)]
    let auth = if let Ok(secret) = std::env::var("LOCAL_OPERATOR_TOKEN") {
        anyhow::ensure!(
            addr.ip().is_loopback(),
            "Local operator requires a loopback bind address"
        );
        anyhow::ensure!(
            secret.len() >= 32,
            "Local operator token must be at least 32 bytes"
        );
        sqlx::query(
            "INSERT INTO operators (firebase_uid) VALUES ('local-operator') ON CONFLICT DO NOTHING",
        )
        .execute(&pool)
        .await?;
        let mut auth = auth;
        auth.local_token = Some(secret);
        auth
    } else {
        auth
    };

    let app = App {
        pool,
        auth: Arc::new(auth),
        uploads: Arc::new(Semaphore::new(2)),
    };
    let schema = schema().data(app.clone()).finish();
    let router = Router::new()
        .route("/health", get(|| async { StatusCode::NO_CONTENT }))
        .route(
            "/graphql",
            post(graphql).layer(DefaultBodyLimit::max(16_384)),
        )
        .route(
            "/posts",
            post(upload).layer(DefaultBodyLimit::max(images::MAX_REQUEST_BYTES)),
        )
        .route("/images/{id}/{variant}", get(image))
        .with_state(Server { app, schema });

    let listener = tokio::net::TcpListener::bind(addr).await?;
    tracing::info!(%addr, "Listening");
    axum::serve(listener, router).await?;
    Ok(())
}

async fn graphql(
    State(server): State<Server>,
    headers: HeaderMap,
    Json(mut request): Json<async_graphql::Request>,
) -> Json<async_graphql::Response> {
    if let Some(operator) = identity::operator(&server.app, &headers).await {
        request = request.data(operator);
    }
    Json(server.schema.execute(request).await)
}

#[derive(Serialize)]
struct CreatedPost {
    id: Uuid,
}

type UploadError = (StatusCode, &'static str);

async fn upload(
    State(server): State<Server>,
    headers: HeaderMap,
    mut multipart: Multipart,
) -> Result<(StatusCode, Json<CreatedPost>), UploadError> {
    let app = server.app;
    let operator = identity::operator(&app, &headers)
        .await
        .ok_or((StatusCode::FORBIDDEN, "forbidden"))?;
    let permit = app
        .uploads
        .clone()
        .try_acquire_owned()
        .map_err(|_| (StatusCode::SERVICE_UNAVAILABLE, "upload_busy"))?;

    let mut fields = HashMap::new();
    let mut files = Vec::new();
    let mut alts = Vec::new();
    let mut total = 0;
    while let Some(mut field) = multipart.next_field().await.map_err(multipart_error)? {
        let name = field.name().unwrap_or_default().to_owned();
        let limit = match name.as_str() {
            "body" | "language" if !fields.contains_key(&name) => 16_384,
            "alt" if alts.len() < images::MAX_IMAGES => 4096,
            "image" if files.len() < images::MAX_IMAGES => images::MAX_FILE_BYTES,
            _ => return Err((StatusCode::BAD_REQUEST, "invalid_fields")),
        };
        let mut bytes = Vec::new();
        while let Some(chunk) = field.chunk().await.map_err(multipart_error)? {
            total += chunk.len();
            if bytes.len() + chunk.len() > limit || total > images::MAX_REQUEST_BYTES {
                return Err((StatusCode::PAYLOAD_TOO_LARGE, "upload_size"));
            }
            bytes.extend_from_slice(&chunk);
        }
        if name == "image" {
            files.push(bytes);
        } else {
            let value = String::from_utf8(bytes)
                .map_err(|_| (StatusCode::BAD_REQUEST, "invalid_fields"))?;
            if name == "alt" {
                alts.push(value);
            } else {
                fields.insert(name, value);
            }
        }
    }

    if files.is_empty() || files.len() != alts.len() {
        return Err((StatusCode::BAD_REQUEST, "invalid_fields"));
    }
    let body = fields.get("body").map_or("", |value| value.trim());
    let language = fields.get("language").map_or("", String::as_str);
    posts::validate(body, language, &alts).map_err(|error| (StatusCode::BAD_REQUEST, error))?;

    let (permit, images) = tokio::task::spawn_blocking(move || {
        let images = files
            .into_iter()
            .zip(alts)
            .map(|(file, alt)| images::prepare(&file).map(|image| (alt, image)))
            .collect::<Result<Vec<_>, _>>();
        (permit, images)
    })
    .await
    .map_err(|error| {
        tracing::error!(%error, "Image worker failed");
        (StatusCode::INTERNAL_SERVER_ERROR, "upload_failed")
    })?;
    let images = images.map_err(|error| (StatusCode::BAD_REQUEST, error))?;

    let id = posts::create(&app.pool, &operator, body, language, images)
        .await
        .map_err(|error| {
            tracing::error!(%error, "Post creation failed");
            (StatusCode::INTERNAL_SERVER_ERROR, "upload_failed")
        })?
        .ok_or((StatusCode::TOO_MANY_REQUESTS, "daily_limit"))?;
    drop(permit);
    Ok((StatusCode::CREATED, Json(CreatedPost { id })))
}

fn multipart_error(error: axum::extract::multipart::MultipartError) -> UploadError {
    if error.status() == StatusCode::PAYLOAD_TOO_LARGE {
        (StatusCode::PAYLOAD_TOO_LARGE, "upload_size")
    } else {
        (StatusCode::BAD_REQUEST, "invalid_fields")
    }
}

async fn image(
    State(server): State<Server>,
    Path((id, variant)): Path<(Uuid, String)>,
) -> Response {
    let thumbnail = match variant.as_str() {
        "thumb.jpg" => true,
        "full.jpg" => false,
        _ => return StatusCode::NOT_FOUND.into_response(),
    };
    let result = sqlx::query_scalar::<_, Vec<u8>>(
        "SELECT CASE WHEN $2 THEN thumbnail ELSE jpeg END FROM post_images WHERE id = $1",
    )
    .bind(id)
    .bind(thumbnail)
    .fetch_optional(&server.app.pool)
    .await;

    match result {
        Ok(Some(jpeg)) => (
            [
                (header::CONTENT_TYPE, "image/jpeg"),
                (header::CACHE_CONTROL, "no-store"),
                (header::X_CONTENT_TYPE_OPTIONS, "nosniff"),
            ],
            jpeg,
        )
            .into_response(),
        Ok(None) => StatusCode::NOT_FOUND.into_response(),
        Err(error) => {
            tracing::error!(%error, "Image lookup failed");
            StatusCode::INTERNAL_SERVER_ERROR.into_response()
        }
    }
}
