use async_graphql::{Context, Enum, Object, Result, SimpleObject};
use uuid::Uuid;

use crate::{
    App, accounts, api_policy,
    identity::Identity,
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
    #[graphql(complexity = "12 * child_complexity + 1")]
    async fn posts(
        &self,
        ctx: &Context<'_>,
        after: Option<String>,
        author: Option<String>,
    ) -> Result<PostPage> {
        Ok(posts::list(
            &ctx.data::<App>()?.pool,
            after.as_deref(),
            author.as_deref(),
        )
        .await?)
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
        Ok(moderation::send_inquiry(&ctx.data::<App>()?.pool, &reply_to, &body).await?)
    }

    async fn close_inquiry(&self, ctx: &Context<'_>, id: Uuid) -> Result<bool> {
        Ok(moderation::close_inquiry(&ctx.data::<App>()?.pool, identity(ctx)?, id).await?)
    }
}
