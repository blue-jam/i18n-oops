use sqlx::{PgConnection, PgPool};
use time::OffsetDateTime;
use uuid::Uuid;

use crate::{images::StoredImage, models::Post};

const POST_FIELDS: &str =
    "p.id, p.body, p.language, p.created_at, p.hidden_at IS NOT NULL AS hidden,
     COALESCE((SELECT jsonb_agg(jsonb_build_object(
         'id', i.id, 'alt', i.alt, 'width', i.width, 'height', i.height
     ) ORDER BY i.position) FROM post_images i WHERE i.post_id = p.id), '[]') AS images,
     (SELECT jsonb_build_object('user_id', a.user_id, 'display_name', a.display_name)
      FROM profiles a WHERE a.firebase_uid = p.owner_uid) AS author,
     COALESCE((SELECT jsonb_agg(to_jsonb(t) ORDER BY t.name_en) FROM post_tags pt
      JOIN tags t ON t.id = pt.tag_id WHERE pt.post_id = p.id), '[]') AS tags";

pub async fn list(
    pool: &PgPool,
    before: Option<(OffsetDateTime, Uuid)>,
    author: Option<&str>,
    tags: &[Uuid],
    popular: bool,
    score: Option<i64>,
) -> sqlx::Result<Vec<Post>> {
    let (date, id) = before.unzip();
    let score_sql = if popular {
        "(extract(epoch FROM p.created_at) +
          604800 * ln(1 + (SELECT count(*) FROM reactions r WHERE r.post_id = p.id)))::bigint"
    } else {
        "0::bigint"
    };
    let statement = format!(
        "WITH candidates AS (
             SELECT p.id, p.created_at, {score_sql} AS score FROM posts p
             WHERE p.hidden_at IS NULL
             AND ($3::text IS NULL OR p.owner_uid = (SELECT firebase_uid FROM profiles WHERE user_id = $3))
             AND NOT EXISTS (
                 SELECT 1 FROM unnest($4::uuid[]) AS wanted(id)
                 WHERE NOT EXISTS (SELECT 1 FROM post_tags WHERE post_id = p.id AND tag_id = wanted.id)
             )
         ), page AS (
             SELECT id, score, created_at FROM candidates
             WHERE $1::timestamptz IS NULL OR (score, created_at, id) < (COALESCE($5::bigint, 0), $1, $2::uuid)
             ORDER BY score DESC, created_at DESC, id DESC LIMIT 13
         )
         SELECT {POST_FIELDS}, page.score FROM page JOIN posts p ON p.id = page.id
         ORDER BY page.score DESC, p.created_at DESC, p.id DESC"
    );
    sqlx::query_as(&statement)
        .bind(date)
        .bind(id)
        .bind(author)
        .bind(tags)
        .bind(score)
        .fetch_all(pool)
        .await
}

pub async fn public_post(pool: &PgPool, id: Uuid) -> sqlx::Result<Option<Post>> {
    let statement = format!(
        "SELECT {POST_FIELDS}, 0::bigint AS score FROM posts p WHERE p.id = $1 AND p.hidden_at IS NULL"
    );
    sqlx::query_as(&statement)
        .bind(id)
        .fetch_optional(pool)
        .await
}

/// The owner's posts that moderation hid, which the public reads leave out.
pub async fn hidden_owned(pool: &PgPool, uid: &str) -> sqlx::Result<Vec<Post>> {
    let statement = format!(
        "SELECT {POST_FIELDS}, 0::bigint AS score FROM posts p
         WHERE p.owner_uid = $1 AND p.hidden_at IS NOT NULL
         ORDER BY p.created_at DESC, p.id DESC LIMIT 30"
    );
    sqlx::query_as(&statement).bind(uid).fetch_all(pool).await
}

pub async fn public_image(
    pool: &PgPool,
    id: Uuid,
    thumbnail: bool,
) -> sqlx::Result<Option<(Vec<u8>, bool)>> {
    sqlx::query_as(
        "SELECT CASE WHEN $2 THEN i.thumbnail ELSE i.jpeg END, p.hidden_at IS NOT NULL FROM post_images i
         JOIN posts p ON p.id = i.post_id WHERE i.id = $1 AND p.hidden_at IS NULL",
    )
    .bind(id)
    .bind(thumbnail)
    .fetch_optional(pool)
    .await
}

pub async fn lock_owner(
    connection: &mut PgConnection,
    id: Uuid,
    uid: &str,
    include_hidden: bool,
) -> sqlx::Result<Option<(String, bool)>> {
    sqlx::query_as(
        "SELECT owner_uid, hidden_at IS NOT NULL FROM posts
         WHERE id = $1 AND owner_uid = $2 AND ($3 OR hidden_at IS NULL) FOR UPDATE",
    )
    .bind(id)
    .bind(uid)
    .bind(include_hidden)
    .fetch_optional(connection)
    .await
}

pub async fn delete_owned(connection: &mut PgConnection, id: Uuid, uid: &str) -> sqlx::Result<()> {
    sqlx::query("DELETE FROM posts WHERE id = $1 AND owner_uid = $2")
        .bind(id)
        .bind(uid)
        .execute(connection)
        .await?;
    Ok(())
}

pub async fn delete_tags(connection: &mut PgConnection, id: Uuid) -> sqlx::Result<()> {
    sqlx::query("DELETE FROM post_tags WHERE post_id = $1")
        .bind(id)
        .execute(connection)
        .await?;
    Ok(())
}

pub async fn insert_tags(
    connection: &mut PgConnection,
    id: Uuid,
    tags: &[Uuid],
) -> sqlx::Result<u64> {
    let result = sqlx::query(
        "INSERT INTO post_tags (post_id, tag_id) SELECT $1, id FROM tags WHERE id = ANY($2)",
    )
    .bind(id)
    .bind(tags)
    .execute(connection)
    .await?;
    Ok(result.rows_affected())
}

pub async fn daily_limit(connection: &mut PgConnection) -> sqlx::Result<i32> {
    sqlx::query_scalar("SELECT daily_post_limit FROM site_settings WHERE id")
        .fetch_one(connection)
        .await
}

/// Today's count of the member and the limit, without locking either.
pub async fn daily_usage(pool: &PgPool, uid: &str) -> sqlx::Result<(i32, i32)> {
    sqlx::query_as(
        "SELECT COALESCE((SELECT count FROM daily_posts
                          WHERE owner_uid = $1 AND day = (now() AT TIME ZONE 'UTC')::date), 0),
                daily_post_limit
         FROM site_settings WHERE id",
    )
    .bind(uid)
    .fetch_one(pool)
    .await
}

pub async fn insert_first_slot(
    connection: &mut PgConnection,
    uid: &str,
    count: i32,
) -> sqlx::Result<bool> {
    let rows = sqlx::query(
        "INSERT INTO daily_posts (owner_uid, day, count)
         VALUES ($1, (now() AT TIME ZONE 'UTC')::date, $2)
         ON CONFLICT (owner_uid, day) DO NOTHING",
    )
    .bind(uid)
    .bind(count)
    .execute(connection)
    .await?
    .rows_affected();
    Ok(rows == 1)
}

pub async fn lock_daily_count(connection: &mut PgConnection, uid: &str) -> sqlx::Result<i32> {
    sqlx::query_scalar(
        "SELECT count FROM daily_posts WHERE owner_uid = $1 AND day = (now() AT TIME ZONE 'UTC')::date FOR UPDATE",
    )
    .bind(uid)
    .fetch_one(connection)
    .await
}

pub async fn set_daily_count(
    connection: &mut PgConnection,
    uid: &str,
    count: i32,
) -> sqlx::Result<()> {
    sqlx::query("UPDATE daily_posts SET count = $2 WHERE owner_uid = $1 AND day = (now() AT TIME ZONE 'UTC')::date")
        .bind(uid)
        .bind(count)
        .execute(connection)
        .await?;
    Ok(())
}

pub async fn insert_post(
    connection: &mut PgConnection,
    id: Uuid,
    uid: &str,
    body: &str,
    language: &str,
) -> sqlx::Result<()> {
    sqlx::query("INSERT INTO posts (id, owner_uid, body, language) VALUES ($1, $2, $3, $4)")
        .bind(id)
        .bind(uid)
        .bind(body)
        .bind(language)
        .execute(connection)
        .await?;
    Ok(())
}

pub async fn insert_image(
    connection: &mut PgConnection,
    post: Uuid,
    position: i16,
    alt: &str,
    image: StoredImage,
) -> sqlx::Result<()> {
    sqlx::query(
        "INSERT INTO post_images (id, post_id, position, alt, width, height, jpeg, thumbnail)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8)",
    )
    .bind(Uuid::new_v4())
    .bind(post)
    .bind(position)
    .bind(alt)
    .bind(image.width)
    .bind(image.height)
    .bind(image.jpeg)
    .bind(image.thumbnail)
    .execute(connection)
    .await?;
    Ok(())
}
