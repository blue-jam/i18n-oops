use async_graphql::{Context, Enum, Object, Result, SimpleObject};
use uuid::Uuid;

use crate::{
    App, accounts, api_policy,
    identity::Identity,
    inquiry_sources::Sender,
    models::{Inquiry, Post, PostPage, Profile, Report, Tag},
    moderation, posts,
    service_error::ServiceError,
};

impl From<ServiceError> for async_graphql::Error {
    fn from(error: ServiceError) -> Self {
        Self::new(error.0)
    }
}

fn identity<'a>(ctx: &'a Context<'_>) -> Result<&'a Identity> {
    ctx.data_opt().ok_or_else(|| "forbidden".into())
}

#[derive(Clone, Copy, Enum, Eq, PartialEq)]
enum AccountStatus {
    Unregistered,
    Member,
    Admin,
    Restricted,
    Withdrawn,
}

impl From<api_policy::AccountStatus> for AccountStatus {
    fn from(status: api_policy::AccountStatus) -> Self {
        match status {
            api_policy::AccountStatus::Unregistered => Self::Unregistered,
            api_policy::AccountStatus::Member => Self::Member,
            api_policy::AccountStatus::Admin => Self::Admin,
            api_policy::AccountStatus::Restricted => Self::Restricted,
            api_policy::AccountStatus::Withdrawn => Self::Withdrawn,
        }
    }
}

#[derive(SimpleObject)]
struct Account {
    status: AccountStatus,
    profile: Option<Profile>,
    default_language: Option<String>,
}

pub struct AccountQuery;
pub struct AccountMutation;
pub struct PostQuery;
pub struct PostMutation;
pub struct ModerationQuery;
pub struct ModerationMutation;
pub struct CommunityQuery;
pub struct CommunityMutation;

#[Object]
impl AccountQuery {
    async fn account(&self, ctx: &Context<'_>) -> Result<Option<Account>> {
        Ok(
            accounts::account(&ctx.data::<App>()?.pool, ctx.data_opt::<Identity>())
                .await?
                .map(|account| Account {
                    status: account.status.into(),
                    profile: account.profile,
                    default_language: account.default_language,
                }),
        )
    }

    async fn profile(&self, ctx: &Context<'_>, user_id: String) -> Result<Option<Profile>> {
        Ok(accounts::profile(&ctx.data::<App>()?.pool, &user_id).await?)
    }
}

#[Object]
impl AccountMutation {
    async fn register(
        &self,
        ctx: &Context<'_>,
        user_id: String,
        display_name: String,
    ) -> Result<Profile> {
        Ok(accounts::register(
            &ctx.data::<App>()?.pool,
            identity(ctx)?,
            &user_id,
            &display_name,
        )
        .await?)
    }

    async fn update_profile(
        &self,
        ctx: &Context<'_>,
        display_name: String,
        default_language: Option<String>,
    ) -> Result<Profile> {
        Ok(accounts::update_profile(
            &ctx.data::<App>()?.pool,
            identity(ctx)?,
            &display_name,
            default_language.as_deref(),
        )
        .await?)
    }

    async fn withdraw(&self, ctx: &Context<'_>) -> Result<bool> {
        Ok(accounts::withdraw(ctx.data::<App>()?, identity(ctx)?).await?)
    }
}

#[Object]
impl PostQuery {
    async fn posts(
        &self,
        ctx: &Context<'_>,
        after: Option<String>,
        author: Option<String>,
        tags: Option<Vec<Uuid>>,
        popular: Option<bool>,
    ) -> Result<PostPage> {
        Ok(posts::list(
            &ctx.data::<App>()?.pool,
            after.as_deref(),
            author.as_deref(),
            &tags.unwrap_or_default(),
            popular.unwrap_or_default(),
        )
        .await?)
    }

    #[graphql(complexity = "30 * child_complexity + 1")]
    async fn hidden_posts(&self, ctx: &Context<'_>) -> Result<Vec<Post>> {
        Ok(posts::hidden_posts(&ctx.data::<App>()?.pool, identity(ctx)?).await?)
    }

    async fn post(&self, ctx: &Context<'_>, id: Uuid) -> Result<Option<Post>> {
        Ok(posts::public_post(&ctx.data::<App>()?.pool, id).await?)
    }
}

#[Object]
impl PostMutation {
    async fn delete_post(&self, ctx: &Context<'_>, id: Uuid) -> Result<bool> {
        Ok(posts::delete_post(&ctx.data::<App>()?.pool, identity(ctx)?, id).await?)
    }

    async fn set_post_tags(&self, ctx: &Context<'_>, id: Uuid, tags: Vec<Uuid>) -> Result<bool> {
        Ok(posts::set_post_tags(&ctx.data::<App>()?.pool, identity(ctx)?, id, tags).await?)
    }
}

#[Object]
impl ModerationQuery {
    #[graphql(complexity = "child_complexity + 100")]
    async fn tags(&self, ctx: &Context<'_>) -> Result<Vec<Tag>> {
        Ok(moderation::tags(&ctx.data::<App>()?.pool).await?)
    }

    #[graphql(complexity = "30 * child_complexity + 1")]
    async fn reports(&self, ctx: &Context<'_>) -> Result<Vec<Report>> {
        Ok(moderation::reports(&ctx.data::<App>()?.pool, identity(ctx)?).await?)
    }

    #[graphql(complexity = "30 * child_complexity + 1")]
    async fn inquiries(&self, ctx: &Context<'_>) -> Result<Vec<Inquiry>> {
        Ok(moderation::inquiries(&ctx.data::<App>()?.pool, identity(ctx)?).await?)
    }
}

#[Object]
impl ModerationMutation {
    async fn report_post(&self, ctx: &Context<'_>, id: Uuid, reason: String) -> Result<bool> {
        Ok(moderation::report_post(&ctx.data::<App>()?.pool, identity(ctx)?, id, &reason).await?)
    }

    async fn hide_post(&self, ctx: &Context<'_>, id: Uuid) -> Result<bool> {
        Ok(moderation::hide_post(&ctx.data::<App>()?.pool, identity(ctx)?, id).await?)
    }

    async fn dismiss_report(&self, ctx: &Context<'_>, id: Uuid) -> Result<bool> {
        Ok(moderation::dismiss_report(&ctx.data::<App>()?.pool, identity(ctx)?, id).await?)
    }

    async fn save_tag(
        &self,
        ctx: &Context<'_>,
        id: Option<Uuid>,
        name_ja: String,
        name_en: String,
    ) -> Result<Tag> {
        Ok(moderation::save_tag(
            &ctx.data::<App>()?.pool,
            identity(ctx)?,
            id,
            &name_ja,
            &name_en,
        )
        .await?)
    }

    async fn send_inquiry(
        &self,
        ctx: &Context<'_>,
        reply_to: String,
        body: String,
    ) -> Result<bool> {
        let app = ctx.data::<App>()?;
        let reservation = app
            .inquiries
            .reserve(ctx.data::<Sender>()?)
            .ok_or_else(|| async_graphql::Error::new("inquiry_limit"))?;
        let sent = moderation::send_inquiry(&app.pool, &reply_to, &body).await?;
        reservation.keep();
        Ok(sent)
    }

    async fn close_inquiry(&self, ctx: &Context<'_>, id: Uuid) -> Result<bool> {
        Ok(moderation::close_inquiry(&ctx.data::<App>()?.pool, identity(ctx)?, id).await?)
    }
}

#[Object]
impl CommunityQuery {
    async fn reactions(
        &self,
        ctx: &Context<'_>,
        id: Uuid,
    ) -> Result<Vec<crate::community::Reaction>> {
        Ok(crate::community::reactions(&ctx.data::<App>()?.pool, id, ctx.data_opt()).await?)
    }

    #[graphql(complexity = "30 * child_complexity + 1")]
    async fn tag_requests(&self, ctx: &Context<'_>) -> Result<Vec<crate::community::TagRequest>> {
        Ok(crate::community::tag_requests(&ctx.data::<App>()?.pool, identity(ctx)?).await?)
    }

    async fn translations(
        &self,
        ctx: &Context<'_>,
        id: Uuid,
    ) -> Result<Vec<crate::translations::Translation>> {
        Ok(crate::translations::public(&ctx.data::<App>()?.pool, id).await?)
    }

    #[graphql(complexity = "20 * child_complexity + 1")]
    async fn pending_translations(
        &self,
        ctx: &Context<'_>,
    ) -> Result<Vec<crate::translations::PendingTranslation>> {
        Ok(crate::translations::pending(&ctx.data::<App>()?.pool, identity(ctx)?).await?)
    }
}

#[Object]
impl CommunityMutation {
    async fn react(
        &self,
        ctx: &Context<'_>,
        id: Uuid,
        kind: crate::community::ReactionKind,
        selected: bool,
    ) -> Result<bool> {
        Ok(
            crate::community::react(&ctx.data::<App>()?.pool, identity(ctx)?, id, kind, selected)
                .await?,
        )
    }

    async fn request_tag(
        &self,
        ctx: &Context<'_>,
        name: String,
        category: crate::community::TagCategory,
        reason: String,
    ) -> Result<bool> {
        Ok(crate::community::request_tag(
            &ctx.data::<App>()?.pool,
            identity(ctx)?,
            &name,
            category,
            &reason,
        )
        .await?)
    }

    async fn review_tag(
        &self,
        ctx: &Context<'_>,
        id: Uuid,
        decision: crate::community::TagDecision,
    ) -> Result<bool> {
        Ok(
            crate::community::review_tag(&ctx.data::<App>()?.pool, identity(ctx)?, id, decision)
                .await?,
        )
    }

    async fn request_translation(
        &self,
        ctx: &Context<'_>,
        id: Uuid,
        language: String,
    ) -> Result<bool> {
        Ok(
            crate::translations::request(&ctx.data::<App>()?.pool, identity(ctx)?, id, &language)
                .await?,
        )
    }

    async fn finish_translation(
        &self,
        ctx: &Context<'_>,
        id: Uuid,
        language: String,
        text: Option<crate::translations::TranslationText>,
    ) -> Result<bool> {
        Ok(crate::translations::finish(
            &ctx.data::<App>()?.pool,
            identity(ctx)?,
            id,
            &language,
            text,
        )
        .await?)
    }
}
