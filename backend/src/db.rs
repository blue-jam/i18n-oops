//! The database handle of the verified operations, its transaction and the role checks.

// Verus reads explicit early returns, not every use of `?`.
#![allow(clippy::question_mark)]

use sqlx::{PgPool, Postgres, Transaction};
use time::{Date, OffsetDateTime};
use uuid::Uuid;
use vstd::prelude::*;

use crate::api_policy::{self, RestrictedOperation};
#[allow(unused_imports)] // Named only in contracts.
use crate::state::World;
#[cfg(verus_only)]
#[allow(unused_imports)] // Named only in contracts.
use crate::state::{has_role, is_public};
use crate::{sql, store};

/// One API operation's database access.
pub struct ApiTx {
    pub(crate) pool: PgPool,
    pub(crate) tx: Option<Transaction<'static, Postgres>>,
    /// Read from the database clock by the inquiry intake.
    pub(crate) checked_at: Option<OffsetDateTime>,
    /// The database's current day, read with the translation limits.
    pub(crate) today: Option<Date>,
}

impl ApiTx {
    pub fn new(pool: &PgPool) -> Self {
        Self {
            pool: pool.clone(),
            tx: None,
            checked_at: None,
            today: None,
        }
    }

    pub(crate) fn connection(&mut self) -> Result<&mut sqlx::PgConnection, ApiError> {
        self.tx.as_deref_mut().ok_or(ApiError::Database)
    }
}

pub(crate) fn log_failure(error: sqlx::Error) -> ApiError {
    tracing::error!(%error, "Database operation failed");
    ApiError::Database
}

impl ApiError {
    /// The code that clients receive.
    pub fn code(self) -> &'static str {
        match self {
            Self::Forbidden => "forbidden",
            Self::Database => "database_unavailable",
            Self::InvalidUserId => "invalid_user_id",
            Self::InvalidDisplayName => "invalid_display_name",
            Self::UserIdTaken => "user_id_taken",
            Self::InvalidLanguage => "invalid_language",
            Self::InvalidBody => "invalid_body",
            Self::InvalidAlt => "invalid_alt",
            Self::InvalidFields => "invalid_fields",
            Self::DailyLimit => "daily_limit",
            Self::InvalidTags => "invalid_tags",
            Self::InvalidReport => "invalid_report",
            Self::InvalidTag => "invalid_tag",
            Self::TagExists => "tag_exists",
            Self::TagLimit => "tag_limit",
            Self::InvalidInquiry => "invalid_inquiry",
            Self::InquiryLimit => "inquiry_limit",
            Self::InvalidTagRequest => "invalid_tag_request",
            Self::TagRequestLimit => "tag_request_limit",
            Self::TranslationDailyLimit => "translation_daily_limit",
            Self::TranslationQueueFull => "translation_queue_full",
            Self::TranslationMemberQueueFull => "translation_member_queue_full",
            Self::ReportDailyLimit => "report_daily_limit",
            Self::InvalidCursor => "invalid_cursor",
        }
    }
}

verus! {

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ApiError {
    Forbidden,
    Database,
    InvalidUserId,
    InvalidDisplayName,
    UserIdTaken,
    InvalidLanguage,
    InvalidBody,
    InvalidAlt,
    InvalidFields,
    DailyLimit,
    InvalidTags,
    InvalidReport,
    InvalidTag,
    TagExists,
    TagLimit,
    InvalidInquiry,
    InquiryLimit,
    InvalidTagRequest,
    TagRequestLimit,
    TranslationDailyLimit,
    TranslationQueueFull,
    TranslationMemberQueueFull,
    ReportDailyLimit,
    InvalidCursor,
}

pub uninterp spec fn world(db: &ApiTx) -> World;

pub open spec fn role_name(operation: RestrictedOperation) -> Seq<char> {
    if api_policy_admin(operation) { "admin"@ } else { "member"@ }
}

pub open spec fn api_policy_admin(operation: RestrictedOperation) -> bool {
    operation == RestrictedOperation::ListReports
        || operation == RestrictedOperation::ListInquiries
        || operation == RestrictedOperation::HidePost
        || operation == RestrictedOperation::DismissReport
        || operation == RestrictedOperation::SaveTag
        || operation == RestrictedOperation::ReviewTags
        || operation == RestrictedOperation::ReviewTranslations
        || operation == RestrictedOperation::CloseInquiry
}

// TRUSTED: begins a PostgreSQL transaction, which starts from the committed data.
#[verifier::external_body]
pub(crate) async fn begin(db: &mut ApiTx) -> (result: Result<(), ApiError>)
    ensures
        world(final(db)).db == world(old(db)).db,
        match result {
            Ok(()) => world(final(db)).pending == world(old(db)).db,
            Err(error) => error == ApiError::Database,
        },
{
    db.tx = Some(db.pool.begin().await.map_err(log_failure)?);
    Ok(())
}

// TRUSTED: commits once and logs the outcome. A commit whose reply is lost is reported as an
// error, so an error says nothing about whether PostgreSQL applied it.
#[verifier::external_body]
pub(crate) async fn commit(db: &mut ApiTx, operation: &'static str) -> (result: Result<(), ApiError>)
    ensures
        match result {
            Ok(()) => world(final(db)).db == world(old(db)).pending,
            Err(error) => error == ApiError::Database && (world(final(db)).db == world(old(db)).db
                || world(final(db)).db == world(old(db)).pending),
        },
{
    let tx = db.tx.take().ok_or(ApiError::Database)?;
    sql::commit(tx, operation).await.map_err(|_| ApiError::Database)
}

// TRUSTED: sql::lock_role selects the identity row only when its kind is `kind` and it is
// enabled, and keeps it locked until commit.
#[verifier::external_body]
async fn lock_role(db: &mut ApiTx, uid: &str, kind: &str) -> (result: Result<Option<(String, bool)>, ApiError>)
    ensures
        world(final(db)) == world(old(db)),
        match result {
            Ok(Some(row)) => world(old(db)).pending.identities.contains_key(uid@)
                && world(old(db)).pending.identities[uid@] == (row.0@, row.1),
            Ok(None) => !has_role(world(old(db)).pending, uid@, kind@),
            Err(error) => error == ApiError::Database,
        },
{
    sql::lock_role(db.connection()?, uid, kind).await.map_err(log_failure)
}

// TRUSTED: reads the committed identity row outside a transaction.
#[verifier::external_body]
pub(crate) async fn read_role(db: &mut ApiTx, uid: &str) -> (result: Result<Option<(String, bool)>, ApiError>)
    ensures
        world(final(db)) == world(old(db)),
        match result {
            Ok(Some(row)) => world(old(db)).db.identities.contains_key(uid@)
                && world(old(db)).db.identities[uid@] == (row.0@, row.1),
            Ok(None) => !world(old(db)).db.identities.contains_key(uid@),
            Err(error) => error == ApiError::Database,
        },
{
    store::accounts::role(&db.pool, uid).await.map_err(log_failure)
}

// TRUSTED: sql::lock_public_post finds a row, and returns its language, exactly when the post
// exists and is not hidden.
#[verifier::external_body]
pub(crate) async fn lock_public_post(db: &mut ApiTx, post: u128) -> (result: Result<Option<String>, ApiError>)
    ensures
        world(final(db)) == world(old(db)),
        match result {
            Ok(Some(language)) => is_public(world(old(db)).pending, post)
                && world(old(db)).pending.posts[post].language == language@,
            Ok(None) => !is_public(world(old(db)).pending, post),
            Err(error) => error == ApiError::Database,
        },
{
    sql::lock_public_post(db.connection()?, Uuid::from_u128(post))
        .await
        .map_err(log_failure)
}

/// Checks the actor's role inside the transaction and holds it until commit.
pub(crate) async fn require_locked_role(db: &mut ApiTx, uid: &str, operation: RestrictedOperation) -> (result: Result<(), ApiError>)
    ensures
        world(final(db)) == world(old(db)),
        match result {
            Ok(()) => has_role(world(old(db)).pending, uid@, role_name(operation)),
            Err(ApiError::Forbidden) => !has_role(world(old(db)).pending, uid@, role_name(operation)),
            Err(error) => error == ApiError::Database,
        },
{
    proof {
        reveal_strlit("member");
        reveal_strlit("admin");
    }
    let required = api_policy::required_role(operation);
    match lock_role(db, uid, required).await {
        Ok(Some(row)) => if api_policy::has_enabled_role(row.0.as_str(), row.1, required) {
            Ok(())
        } else {
            Err(ApiError::Forbidden)
        },
        Ok(None) => Err(ApiError::Forbidden),
        Err(error) => Err(error),
    }
}

/// Checks the actor's committed role for an operation that only reads.
pub async fn require_role(db: &mut ApiTx, uid: &str, operation: RestrictedOperation) -> (result: Result<(), ApiError>)
    ensures
        world(final(db)) == world(old(db)),
        match result {
            Ok(()) => has_role(world(old(db)).db, uid@, role_name(operation)),
            Err(ApiError::Forbidden) => !has_role(world(old(db)).db, uid@, role_name(operation)),
            Err(error) => error == ApiError::Database,
        },
{
    proof {
        reveal_strlit("member");
        reveal_strlit("admin");
    }
    let required = api_policy::required_role(operation);
    match read_role(db, uid).await {
        Ok(Some(row)) => if api_policy::has_enabled_role(row.0.as_str(), row.1, required) {
            Ok(())
        } else {
            Err(ApiError::Forbidden)
        },
        Ok(None) => Err(ApiError::Forbidden),
        Err(error) => Err(error),
    }
}

} // verus!
