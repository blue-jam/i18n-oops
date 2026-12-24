use async_graphql::{Context, Error, Object, Result, SimpleObject};
use serde::Deserialize;
use sqlx::{PgPool, types::Json};
use time::{OffsetDateTime, format_description::well_known::Rfc3339};
use unicode_segmentation::UnicodeSegmentation;
use uuid::Uuid;

use crate::{App, identity, images::StoredImage};

#[derive(Clone, Deserialize, SimpleObject)]
pub struct PostImage {
    pub id: Uuid,
    pub alt: String,
    pub width: i32,
    pub height: i32,
}

#[derive(Clone, SimpleObject, sqlx::FromRow)]
#[graphql(complex)]
pub struct Post {
    pub id: Uuid,
    pub body: String,
    pub language: String,
    pub created_at: OffsetDateTime,
    #[graphql(skip)]
    images: Json<Vec<PostImage>>,
}

#[async_graphql::ComplexObject]
impl Post {
    async fn images(&self) -> &[PostImage] {
        &self.images
    }
}

#[derive(SimpleObject)]
struct PostPage {
    items: Vec<Post>,
    next_cursor: Option<String>,
}

pub struct Query;
pub struct Mutation;

fn db_error(error: sqlx::Error) -> Error {
    tracing::error!(%error, "Database operation failed");
    Error::new("database_unavailable")
}

const POST_FIELDS: &str = "p.id, p.body, p.language, p.created_at,
     COALESCE((SELECT jsonb_agg(jsonb_build_object(
         'id', i.id, 'alt', i.alt, 'width', i.width, 'height', i.height
     ) ORDER BY i.position) FROM post_images i WHERE i.post_id = p.id), '[]') AS images";

#[Object]
impl Query {
    #[graphql(complexity = "12 * child_complexity + 1")]
    async fn posts(&self, ctx: &Context<'_>, after: Option<String>) -> Result<PostPage> {
        let app = ctx.data::<App>()?;
        let (date, id) = if let Some(after) = after {
            let (date, id) = after.split_once('|').ok_or("invalid_cursor")?;
            (
                Some(OffsetDateTime::parse(date, &Rfc3339).map_err(|_| "invalid_cursor")?),
                Some(id.parse::<Uuid>().map_err(|_| "invalid_cursor")?),
            )
        } else {
            (None, None)
        };

        let query = format!(
            "SELECT {POST_FIELDS} FROM posts p
             WHERE $1::timestamptz IS NULL OR (p.created_at, p.id) < ($1, $2::uuid)
             ORDER BY p.created_at DESC, p.id DESC LIMIT 13"
        );
        let mut items = sqlx::query_as::<_, Post>(&query)
            .bind(date)
            .bind(id)
            .fetch_all(&app.pool)
            .await
            .map_err(db_error)?;

        let has_more = items.len() > 12;
        items.truncate(12);
        let next_cursor = items.last().filter(|_| has_more).map(|item| {
            format!(
                "{}|{}",
                item.created_at
                    .format(&Rfc3339)
                    .expect("Post creation dates fit RFC 3339"),
                item.id
            )
        });
        Ok(PostPage { items, next_cursor })
    }

    async fn post(&self, ctx: &Context<'_>, id: Uuid) -> Result<Option<Post>> {
        let app = ctx.data::<App>()?;
        let query = format!("SELECT {POST_FIELDS} FROM posts p WHERE p.id = $1");
        sqlx::query_as::<_, Post>(&query)
            .bind(id)
            .fetch_optional(&app.pool)
            .await
            .map_err(db_error)
    }

    async fn operator(&self, ctx: &Context<'_>) -> bool {
        ctx.data_opt::<identity::Operator>().is_some()
    }
}

#[Object]
impl Mutation {
    async fn delete_post(&self, ctx: &Context<'_>, id: Uuid) -> Result<bool> {
        let app = ctx.data::<App>()?;
        let operator = ctx.data_opt::<identity::Operator>().ok_or("forbidden")?;
        let result = sqlx::query(
            "DELETE FROM posts WHERE id = $1 AND owner_uid = $2
             AND EXISTS (SELECT 1 FROM operators WHERE firebase_uid = $2 AND enabled)",
        )
        .bind(id)
        .bind(&operator.0)
        .execute(&app.pool)
        .await
        .map_err(db_error)?;
        Ok(result.rows_affected() == 1)
    }
}

pub fn validate(body: &str, language: &str, alts: &[String]) -> Result<(), &'static str> {
    if body.trim().is_empty() || body.len() > 16_384 || body.graphemes(true).count() > 1000 {
        return Err("invalid_body");
    }
    if !matches!(language, "ja" | "en") {
        return Err("invalid_language");
    }
    if body.contains('\0')
        || alts
            .iter()
            .any(|alt| alt.contains('\0') || alt.len() > 4096 || alt.graphemes(true).count() > 500)
    {
        return Err(if body.contains('\0') {
            "invalid_body"
        } else {
            "invalid_alt"
        });
    }
    Ok(())
}

pub async fn create(
    pool: &PgPool,
    operator: &identity::Operator,
    body: &str,
    language: &str,
    images: Vec<(String, StoredImage)>,
) -> Result<Option<Uuid>, sqlx::Error> {
    let mut tx = pool.begin().await?;
    let exists = sqlx::query_scalar::<_, String>(
        "SELECT firebase_uid FROM operators WHERE firebase_uid = $1 AND enabled FOR SHARE",
    )
    .bind(&operator.0)
    .fetch_optional(&mut *tx)
    .await?;
    if exists.is_none() {
        return Ok(None);
    }

    // A single upsert serializes concurrent writes. Deleting a post does not refund a slot.
    let slot = sqlx::query_scalar::<_, i32>(
        "INSERT INTO daily_posts (owner_uid, day, count)
         VALUES ($1, (now() AT TIME ZONE 'UTC')::date, 1)
         ON CONFLICT (owner_uid, day) DO UPDATE SET count = daily_posts.count + 1
         WHERE daily_posts.count < (SELECT daily_post_limit FROM site_settings WHERE id)
         RETURNING count",
    )
    .bind(&operator.0)
    .fetch_optional(&mut *tx)
    .await?;
    if slot.is_none() {
        return Ok(None);
    }

    let id = Uuid::new_v4();
    sqlx::query("INSERT INTO posts (id, owner_uid, body, language) VALUES ($1, $2, $3, $4)")
        .bind(id)
        .bind(&operator.0)
        .bind(body)
        .bind(language)
        .execute(&mut *tx)
        .await?;
    for (position, (alt, image)) in images.into_iter().enumerate() {
        sqlx::query(
            "INSERT INTO post_images (id, post_id, position, alt, width, height, jpeg, thumbnail)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8)",
        )
        .bind(Uuid::new_v4())
        .bind(id)
        .bind(position as i16)
        .bind(alt)
        .bind(image.width)
        .bind(image.height)
        .bind(image.jpeg)
        .bind(image.thumbnail)
        .execute(&mut *tx)
        .await?;
    }
    tx.commit().await?;
    Ok(Some(id))
}
