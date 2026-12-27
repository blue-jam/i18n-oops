//! The records that the queries return and the API responds with. They live outside the verified
//! crate, which treats them as opaque: their derives generate code that Verus does not read.

use async_graphql::SimpleObject;
use serde::Deserialize;
use sqlx::types::Json;
use time::OffsetDateTime;
use uuid::Uuid;

#[derive(Clone, SimpleObject, sqlx::FromRow)]
pub struct Profile {
    pub user_id: String,
    pub display_name: String,
}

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
    pub hidden: bool,
    #[graphql(skip)]
    images: Json<Vec<PostImage>>,
    #[graphql(skip)]
    pub author: Option<Json<PublicAuthor>>,
    #[graphql(skip)]
    tags: Json<Vec<Tag>>,
    #[graphql(skip)]
    pub score: i64,
}

#[derive(Clone, Deserialize)]
pub struct PublicAuthor {
    pub user_id: String,
    display_name: String,
}

#[async_graphql::ComplexObject]
impl Post {
    async fn images(&self) -> &[PostImage] {
        &self.images
    }

    async fn author(&self) -> Option<Profile> {
        self.author.as_ref().map(|author| Profile {
            user_id: author.user_id.clone(),
            display_name: author.display_name.clone(),
        })
    }

    async fn tags(&self) -> &[Tag] {
        &self.tags
    }
}

#[derive(Clone, Deserialize, SimpleObject, sqlx::FromRow)]
pub struct Tag {
    pub id: Uuid,
    name_ja: String,
    name_en: String,
    category: String,
}

#[derive(SimpleObject, sqlx::FromRow)]
pub struct Report {
    id: Uuid,
    post_id: Uuid,
    post_body: String,
    reason: String,
    created_at: OffsetDateTime,
    #[graphql(skip)]
    pub reviewed: bool,
    #[graphql(skip)]
    pub hidden: bool,
}

#[derive(SimpleObject, sqlx::FromRow)]
pub struct Inquiry {
    id: Uuid,
    reply_to: String,
    body: String,
    created_at: OffsetDateTime,
    #[graphql(skip)]
    pub reviewed: bool,
}

#[derive(SimpleObject, sqlx::FromRow)]
pub struct Translation {
    language: String,
    status: String,
    body: Option<String>,
    alts: Option<Vec<String>>,
    machine: Option<bool>,
}

#[derive(SimpleObject, sqlx::FromRow)]
pub struct PendingTranslation {
    post_id: Uuid,
    body: String,
    original_language: String,
    language: String,
    alts: Vec<String>,
}

#[derive(SimpleObject, sqlx::FromRow)]
pub struct Reaction {
    kind: String,
    count: i64,
    selected: bool,
}

#[derive(SimpleObject, sqlx::FromRow)]
pub struct TagRequest {
    id: Uuid,
    name: String,
    category: String,
    reason: String,
}
