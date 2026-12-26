//! Records shared by the storage adapter and public response types.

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
    pub(crate) hidden: bool,
    #[graphql(skip)]
    images: Json<Vec<PostImage>>,
    #[graphql(skip)]
    pub(crate) author: Option<Json<PublicAuthor>>,
    #[graphql(skip)]
    tags: Json<Vec<Tag>>,
    #[graphql(skip)]
    pub(crate) score: i64,
}

#[derive(Clone, Deserialize)]
pub(crate) struct PublicAuthor {
    pub(crate) user_id: String,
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

#[derive(SimpleObject)]
pub struct PostPage {
    #[graphql(complexity = "crate::api_policy::PAGE_LIMIT * child_complexity + 1")]
    pub items: Vec<Post>,
    pub next_cursor: Option<String>,
}

#[derive(Clone, Deserialize, SimpleObject, sqlx::FromRow)]
pub struct Tag {
    pub(crate) id: Uuid,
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
    pub(crate) reviewed: bool,
    #[graphql(skip)]
    pub(crate) hidden: bool,
}

#[derive(SimpleObject, sqlx::FromRow)]
pub struct Inquiry {
    id: Uuid,
    reply_to: String,
    body: String,
    created_at: OffsetDateTime,
    #[graphql(skip)]
    pub(crate) reviewed: bool,
}
