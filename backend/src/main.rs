mod auth;
mod graphql;
mod identity;
mod inputs;
mod inquiry_sources;
mod query_limits;
mod upload_attempts;

use i18n_oops_api::{
    api_policy,
    db::{ApiError, ApiTx, require_role},
    images, posts, store,
};

use std::{collections::HashMap, net::SocketAddr, sync::Arc};

use anyhow::Context as _;
use async_graphql::{EmptySubscription, MergedObject, Schema};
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

#[derive(MergedObject)]
struct Query(
    graphql::PostQuery,
    graphql::AccountQuery,
    graphql::ModerationQuery,
    graphql::CommunityQuery,
);

#[derive(MergedObject)]
struct Mutation(
    graphql::PostMutation,
    graphql::AccountMutation,
    graphql::ModerationMutation,
    graphql::CommunityMutation,
);

type ApiSchema = Schema<Query, Mutation, EmptySubscription>;

#[derive(Clone)]
pub struct App {
    pool: PgPool,
    auth: Arc<auth::Auth>,
    uploads: Arc<Semaphore>,
    attempts: Arc<upload_attempts::UploadAttempts>,
    inquiries: Arc<inquiry_sources::InquirySources>,
}

#[derive(Clone)]
struct Server {
    app: App,
    schema: ApiSchema,
}

fn schema() -> async_graphql::SchemaBuilder<Query, Mutation, EmptySubscription> {
    Schema::build(
        Query(
            graphql::PostQuery,
            graphql::AccountQuery,
            graphql::ModerationQuery,
            graphql::CommunityQuery,
        ),
        Mutation(
            graphql::PostMutation,
            graphql::AccountMutation,
            graphql::ModerationMutation,
            graphql::CommunityMutation,
        ),
        EmptySubscription,
    )
    .limit_depth(8)
    .limit_complexity(200)
    .extension(query_limits::RootLimit)
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    if std::env::args().nth(1).as_deref() == Some("--schema") {
        print!("{}", schema().finish().sdl());
        return Ok(());
    }

    // Open the local path directly because dotenvy's discovery skips named pipes.
    let config = dotenvy::from_path(".env").or_else(|error| {
        if error.not_found() {
            dotenvy::dotenv().map(|_| ())
        } else {
            Err(error)
        }
    });
    if let Err(error) = config
        && !error.not_found()
    {
        anyhow::bail!("Could not read .env. Check the mount and the dotenv syntax.");
    }
    tracing_subscriber::fmt::init();
    let addr: SocketAddr = std::env::var("BIND_ADDR")
        .unwrap_or_else(|_| "127.0.0.1:4000".into())
        .parse()
        .context("Invalid BIND_ADDR")?;
    let pool = PgPoolOptions::new()
        .max_connections(8)
        .connect(
            &std::env::var("DATABASE_URL")
                .context("DATABASE_URL is required in the process environment or backend/.env")?,
        )
        .await?;
    sqlx::migrate!().run(&pool).await?;

    let auth = auth::Auth::new(
        std::env::var("FIREBASE_PROJECT_ID").unwrap_or_default(),
        std::env::var("FIREBASE_WEB_API_KEY").unwrap_or_default(),
    )?;
    #[cfg(debug_assertions)]
    let auth = {
        let mut auth = auth;
        for (name, uid) in [
            ("LOCAL_TEST_MEMBER_TOKEN", "local-test-member"),
            ("LOCAL_TEST_OTHER_TOKEN", "local-test-other"),
            ("LOCAL_TEST_ADMIN_TOKEN", "local-test-admin"),
        ] {
            if let Ok(secret) = std::env::var(name) {
                anyhow::ensure!(
                    addr.ip().is_loopback(),
                    "Test credentials require a loopback bind address"
                );
                anyhow::ensure!(secret.len() >= 32, "{name} must be at least 32 bytes");
                anyhow::ensure!(
                    auth.test_tokens
                        .iter()
                        .all(|(_, existing)| *existing != secret),
                    "Test credentials must be different"
                );
                auth.test_tokens.push((uid, secret));
            }
        }
        anyhow::ensure!(
            auth.test_tokens.is_empty()
                || std::env::var("FIREBASE_PROJECT_ID")
                    .unwrap_or_default()
                    .is_empty(),
            "Test credentials require a separate backend without Firebase configured"
        );
        auth
    };

    let app = App {
        pool,
        auth: Arc::new(auth),
        uploads: Arc::new(Semaphore::new(2)),
        attempts: Arc::default(),
        inquiries: Arc::default(),
    };
    let schema = schema().data(app.clone()).finish();
    tokio::spawn(store::expire_records(app.pool.clone()));
    let router = Router::new()
        .route("/health", get(|| async { StatusCode::NO_CONTENT }))
        .route(
            "/graphql",
            post(graphql).layer(DefaultBodyLimit::max(128 * 1024)),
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
    if let Some(identity) = identity::authenticate(&server.app, &headers).await {
        request = request.data(identity);
    }
    // Only the web server, which overwrites this header, can reach the API.
    let address = headers
        .get("x-client-ip")
        .and_then(|value| value.to_str().ok());
    request = request.data(inquiry_sources::Sender::new(address));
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
    let identity = identity::authenticate(&app, &headers)
        .await
        .ok_or((StatusCode::FORBIDDEN, "forbidden"))?;
    require_role(
        &mut ApiTx::new(&app.pool),
        &identity.uid,
        api_policy::RestrictedOperation::PublishPost,
    )
    .await
    .map_err(|error| match error {
        ApiError::Forbidden => (StatusCode::FORBIDDEN, "forbidden"),
        _ => (StatusCode::INTERNAL_SERVER_ERROR, "upload_failed"),
    })?;
    posts::check_daily_slot(&mut ApiTx::new(&app.pool), &identity.uid)
        .await
        .map_err(|error| match error {
            ApiError::DailyLimit => (StatusCode::TOO_MANY_REQUESTS, "daily_limit"),
            _ => (StatusCode::INTERNAL_SERVER_ERROR, "upload_failed"),
        })?;
    let permit = app
        .uploads
        .clone()
        .try_acquire_owned()
        .map_err(|_| (StatusCode::SERVICE_UNAVAILABLE, "upload_busy"))?;
    let attempt = app
        .attempts
        .start(&identity.uid)
        .map_err(|refusal| match refusal {
            upload_attempts::Refusal::InProgress => {
                (StatusCode::SERVICE_UNAVAILABLE, "upload_busy")
            }
            upload_attempts::Refusal::TooManyFailures => {
                (StatusCode::TOO_MANY_REQUESTS, "upload_attempt_limit")
            }
        })?;

    let mut fields = HashMap::new();
    let mut files = Vec::new();
    let mut tags: Vec<Uuid> = Vec::new();
    let mut alts = Vec::new();
    let mut total = 0;
    while let Some(mut field) = multipart.next_field().await.map_err(multipart_error)? {
        let name = field.name().unwrap_or_default().to_owned();
        let Some((kind, limit)) = api_policy::next_upload_field(
            &name,
            fields.contains_key("body"),
            fields.contains_key("language"),
            files.len(),
            alts.len(),
            tags.len(),
        ) else {
            return Err((StatusCode::BAD_REQUEST, "invalid_fields"));
        };
        let mut bytes = Vec::new();
        while let Some(chunk) = field.chunk().await.map_err(multipart_error)? {
            if !api_policy::upload_chunk_fits(
                bytes.len(),
                total,
                chunk.len(),
                limit,
                images::MAX_REQUEST_BYTES,
            ) {
                return Err((StatusCode::PAYLOAD_TOO_LARGE, "upload_size"));
            }
            total += chunk.len();
            bytes.extend_from_slice(&chunk);
        }
        match kind {
            api_policy::UploadField::Image => files.push(bytes),
            api_policy::UploadField::Alt => alts.push(
                String::from_utf8(bytes)
                    .map_err(|_| (StatusCode::BAD_REQUEST, "invalid_fields"))?,
            ),
            api_policy::UploadField::Tag => {
                let value = String::from_utf8(bytes)
                    .map_err(|_| (StatusCode::BAD_REQUEST, "invalid_fields"))?;
                tags.push(
                    value
                        .parse()
                        .map_err(|_| (StatusCode::BAD_REQUEST, "invalid_tags"))?,
                );
            }
            api_policy::UploadField::Body | api_policy::UploadField::Language => {
                let value = String::from_utf8(bytes)
                    .map_err(|_| (StatusCode::BAD_REQUEST, "invalid_fields"))?;
                fields.insert(name, value);
            }
        }
    }

    if !api_policy::image_fields_complete(files.len(), alts.len()) {
        return Err((StatusCode::BAD_REQUEST, "invalid_fields"));
    }
    let body = fields.get("body").map_or("", |value| value.trim());
    let language = fields.get("language").map_or("", String::as_str);
    posts::check_content(body, language, &alts)
        .map_err(|error| (StatusCode::BAD_REQUEST, error.code()))?;

    let (permit, attempt, images) = tokio::task::spawn_blocking(move || {
        let images = files
            .into_iter()
            .map(|file| images::prepare(&file))
            .collect::<Result<Vec<_>, _>>();
        (permit, attempt, images)
    })
    .await
    .map_err(|error| {
        tracing::error!(%error, "Image worker failed");
        (StatusCode::INTERNAL_SERVER_ERROR, "upload_failed")
    })?;
    let images = images.map_err(|error| (StatusCode::BAD_REQUEST, error))?;

    let tags: Vec<u128> = tags.iter().map(Uuid::as_u128).collect();
    let id = posts::create(
        &mut ApiTx::new(&app.pool),
        &identity.uid,
        body,
        language,
        &alts,
        images,
        &tags,
    )
    .await
    .map_err(|error| match error {
        ApiError::Forbidden => (StatusCode::FORBIDDEN, "forbidden"),
        ApiError::DailyLimit => (StatusCode::TOO_MANY_REQUESTS, "daily_limit"),
        ApiError::InvalidTags => (StatusCode::BAD_REQUEST, "invalid_tags"),
        _ => (StatusCode::INTERNAL_SERVER_ERROR, "upload_failed"),
    })?;
    attempt.succeeded();
    drop(permit);
    Ok((
        StatusCode::CREATED,
        Json(CreatedPost {
            id: Uuid::from_u128(id),
        }),
    ))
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
    let result =
        posts::public_image(&mut ApiTx::new(&server.app.pool), id.as_u128(), &variant).await;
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
        Err(_) => StatusCode::INTERNAL_SERVER_ERROR.into_response(),
    }
}
