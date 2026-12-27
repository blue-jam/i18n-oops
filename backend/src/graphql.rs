use async_graphql::{Context, Enum, Object, Result, SimpleObject};
use i18n_oops_api::{
    accounts, api_policy, community,
    db::{ApiError, ApiTx},
    models::{
        Inquiry, PendingTranslation, Post, PostPage, Profile, Reaction, Report, Tag, TagRequest,
        Translation,
    },
    moderation, posts,
    react::{self, ReactError, ReactTx},
    translations,
    withdraw::{self, WithdrawError, WithdrawWorld},
};
use uuid::Uuid;

use crate::{
    App,
    identity::Identity,
    inputs::{ReactionKind, TagCategory, TagDecision, TranslationText},
    inquiry_sources::Sender,
};

fn error(error: ApiError) -> async_graphql::Error {
    async_graphql::Error::new(error.code())
}

fn identity<'a>(ctx: &'a Context<'_>) -> Result<&'a Identity> {
    ctx.data_opt().ok_or_else(|| "forbidden".into())
}

/// The database access of one operation.
fn database(ctx: &Context<'_>) -> Result<ApiTx> {
    Ok(ApiTx::new(&ctx.data::<App>()?.pool))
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
        let actor = ctx
            .data_opt::<Identity>()
            .map(|identity| identity.uid.as_str());
        let account = accounts::account(&mut database(ctx)?, actor)
            .await
            .map_err(error)?;
        Ok(account.map(|account| Account {
            status: account.status.into(),
            profile: account.profile,
            default_language: account.default_language,
        }))
    }

    async fn profile(&self, ctx: &Context<'_>, user_id: String) -> Result<Option<Profile>> {
        accounts::profile(&mut database(ctx)?, &user_id)
            .await
            .map_err(error)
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
        accounts::register(
            &mut database(ctx)?,
            &identity(ctx)?.uid,
            &user_id,
            &display_name,
        )
        .await
        .map_err(error)
    }

    async fn update_profile(
        &self,
        ctx: &Context<'_>,
        display_name: String,
        default_language: Option<String>,
    ) -> Result<Profile> {
        accounts::update_profile(
            &mut database(ctx)?,
            &identity(ctx)?.uid,
            &display_name,
            default_language.as_deref(),
        )
        .await
        .map_err(error)
    }

    async fn withdraw(&self, ctx: &Context<'_>) -> Result<bool> {
        let app = ctx.data::<App>()?;
        let identity = identity(ctx)?;
        let deletion = app.auth.clone().account_deletion(identity.token.clone());
        let mut world = WithdrawWorld::new(app.pool.clone(), deletion);
        withdraw::withdraw(&mut world, &identity.uid, identity.auth_time)
            .await
            .map_err(|error| {
                async_graphql::Error::new(match error {
                    WithdrawError::ReauthenticationRequired => "reauthentication_required",
                    WithdrawError::Unavailable => "withdrawal_unavailable",
                    WithdrawError::Forbidden => "forbidden",
                    WithdrawError::FirebaseDeletionPending => "firebase_deletion_pending",
                    WithdrawError::Database => "database_unavailable",
                })
            })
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
        posts::list(
            &mut database(ctx)?,
            after.as_deref(),
            author.as_deref(),
            &tags.unwrap_or_default(),
            popular.unwrap_or_default(),
        )
        .await
        .map_err(error)
    }

    #[graphql(complexity = "30 * child_complexity + 1")]
    async fn hidden_posts(&self, ctx: &Context<'_>) -> Result<Vec<Post>> {
        posts::hidden_posts(&mut database(ctx)?, &identity(ctx)?.uid)
            .await
            .map_err(error)
    }

    async fn post(&self, ctx: &Context<'_>, id: Uuid) -> Result<Option<Post>> {
        posts::public_post(&mut database(ctx)?, id.as_u128())
            .await
            .map_err(error)
    }
}

#[Object]
impl PostMutation {
    async fn delete_post(&self, ctx: &Context<'_>, id: Uuid) -> Result<bool> {
        posts::delete_post(&mut database(ctx)?, &identity(ctx)?.uid, id.as_u128())
            .await
            .map_err(error)
    }

    async fn set_post_tags(&self, ctx: &Context<'_>, id: Uuid, tags: Vec<Uuid>) -> Result<bool> {
        let tags: Vec<u128> = tags.iter().map(Uuid::as_u128).collect();
        posts::set_post_tags(
            &mut database(ctx)?,
            &identity(ctx)?.uid,
            id.as_u128(),
            &tags,
        )
        .await
        .map_err(error)
    }
}

#[Object]
impl ModerationQuery {
    #[graphql(complexity = "child_complexity + 100")]
    async fn tags(&self, ctx: &Context<'_>) -> Result<Vec<Tag>> {
        moderation::tags(&mut database(ctx)?).await.map_err(error)
    }

    #[graphql(complexity = "30 * child_complexity + 1")]
    async fn reports(&self, ctx: &Context<'_>) -> Result<Vec<Report>> {
        moderation::reports(&mut database(ctx)?, &identity(ctx)?.uid)
            .await
            .map_err(error)
    }

    #[graphql(complexity = "30 * child_complexity + 1")]
    async fn inquiries(&self, ctx: &Context<'_>) -> Result<Vec<Inquiry>> {
        moderation::inquiries(&mut database(ctx)?, &identity(ctx)?.uid)
            .await
            .map_err(error)
    }
}

#[Object]
impl ModerationMutation {
    async fn report_post(&self, ctx: &Context<'_>, id: Uuid, reason: String) -> Result<bool> {
        moderation::report_post(
            &mut database(ctx)?,
            &identity(ctx)?.uid,
            id.as_u128(),
            &reason,
        )
        .await
        .map_err(error)
    }

    async fn hide_post(&self, ctx: &Context<'_>, id: Uuid) -> Result<bool> {
        moderation::hide_post(&mut database(ctx)?, &identity(ctx)?.uid, id.as_u128())
            .await
            .map_err(error)
    }

    async fn dismiss_report(&self, ctx: &Context<'_>, id: Uuid) -> Result<bool> {
        moderation::dismiss_report(&mut database(ctx)?, &identity(ctx)?.uid, id.as_u128())
            .await
            .map_err(error)
    }

    async fn save_tag(
        &self,
        ctx: &Context<'_>,
        id: Option<Uuid>,
        name_ja: String,
        name_en: String,
    ) -> Result<Tag> {
        moderation::save_tag(
            &mut database(ctx)?,
            &identity(ctx)?.uid,
            id.map(|id| id.as_u128()),
            &name_ja,
            &name_en,
        )
        .await
        .map_err(error)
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
            .ok_or_else(|| error(ApiError::InquiryLimit))?;
        let sent = moderation::send_inquiry(&mut database(ctx)?, &reply_to, &body)
            .await
            .map_err(error)?;
        reservation.keep();
        Ok(sent)
    }

    async fn close_inquiry(&self, ctx: &Context<'_>, id: Uuid) -> Result<bool> {
        moderation::close_inquiry(&mut database(ctx)?, &identity(ctx)?.uid, id.as_u128())
            .await
            .map_err(error)
    }
}

#[Object]
impl CommunityQuery {
    async fn reactions(&self, ctx: &Context<'_>, id: Uuid) -> Result<Vec<Reaction>> {
        let actor = ctx
            .data_opt::<Identity>()
            .map(|identity| identity.uid.as_str());
        community::reactions(&mut database(ctx)?, id.as_u128(), actor)
            .await
            .map_err(error)
    }

    #[graphql(complexity = "30 * child_complexity + 1")]
    async fn tag_requests(&self, ctx: &Context<'_>) -> Result<Vec<TagRequest>> {
        community::tag_requests(&mut database(ctx)?, &identity(ctx)?.uid)
            .await
            .map_err(error)
    }

    async fn translations(&self, ctx: &Context<'_>, id: Uuid) -> Result<Vec<Translation>> {
        translations::public(&mut database(ctx)?, id.as_u128())
            .await
            .map_err(error)
    }

    #[graphql(complexity = "20 * child_complexity + 1")]
    async fn pending_translations(&self, ctx: &Context<'_>) -> Result<Vec<PendingTranslation>> {
        translations::pending(&mut database(ctx)?, &identity(ctx)?.uid)
            .await
            .map_err(error)
    }
}

#[Object]
impl CommunityMutation {
    async fn react(
        &self,
        ctx: &Context<'_>,
        id: Uuid,
        kind: ReactionKind,
        selected: bool,
    ) -> Result<bool> {
        let identity = identity(ctx)?;
        let failed = |error| {
            async_graphql::Error::new(match error {
                ReactError::Forbidden => "forbidden",
                ReactError::Database => "database_unavailable",
            })
        };
        let mut tx = ReactTx::begin(&ctx.data::<App>()?.pool)
            .await
            .map_err(failed)?;
        react::react(&mut tx, &identity.uid, id.as_u128(), kind.into(), selected)
            .await
            .map_err(failed)
    }

    async fn request_tag(
        &self,
        ctx: &Context<'_>,
        name: String,
        category: TagCategory,
        reason: String,
    ) -> Result<bool> {
        community::request_tag(
            &mut database(ctx)?,
            &identity(ctx)?.uid,
            &name,
            category.key(),
            &reason,
        )
        .await
        .map_err(error)
    }

    async fn review_tag(&self, ctx: &Context<'_>, id: Uuid, decision: TagDecision) -> Result<bool> {
        community::review_tag(
            &mut database(ctx)?,
            &identity(ctx)?.uid,
            id.as_u128(),
            decision.into(),
        )
        .await
        .map_err(error)
    }

    async fn request_translation(
        &self,
        ctx: &Context<'_>,
        id: Uuid,
        language: String,
    ) -> Result<bool> {
        translations::request(
            &mut database(ctx)?,
            &identity(ctx)?.uid,
            id.as_u128(),
            &language,
        )
        .await
        .map_err(error)
    }

    async fn finish_translation(
        &self,
        ctx: &Context<'_>,
        id: Uuid,
        language: String,
        text: Option<TranslationText>,
    ) -> Result<bool> {
        translations::finish(
            &mut database(ctx)?,
            &identity(ctx)?.uid,
            id.as_u128(),
            &language,
            text.map(Into::into),
        )
        .await
        .map_err(error)
    }
}
