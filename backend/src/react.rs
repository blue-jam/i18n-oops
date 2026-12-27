//! The `react` operation: the production code and its database calls. The specification is in
//! `react_spec.rs`.

use sqlx::{PgPool, Postgres, Transaction};
use uuid::Uuid;
use vstd::prelude::*;

use crate::api_policy::{self, RestrictedOperation};
#[cfg(verus_only)]
use crate::react_spec::{
    assumed_commit, assumed_lock_public_post, assumed_lock_role, assumed_set_reaction,
    forbidden_means_non_member, non_member_changes_nothing, not_found_means_unpublished,
    success_adds_the_reaction, success_is_authorized_and_committed, success_keeps_roles_and_posts,
    success_removes_the_reaction, tx_view, unpublished_post_changes_nothing,
};
use crate::sql;

impl ReactionKind {
    fn key(self) -> &'static str {
        match self {
            Self::Like => "like",
            Self::Relate => "relate",
            Self::Learn => "learn",
        }
    }
}

fn log_failure(error: sqlx::Error) -> ReactError {
    tracing::error!(%error, "Database operation failed");
    ReactError::Database
}

/// One `react` transaction.
pub struct ReactTx {
    tx: Option<Transaction<'static, Postgres>>,
}

impl ReactTx {
    pub async fn begin(pool: &PgPool) -> Result<Self, ReactError> {
        let tx = pool.begin().await.map_err(log_failure)?;
        Ok(Self { tx: Some(tx) })
    }

    fn connection(&mut self) -> Result<&mut sqlx::PgConnection, ReactError> {
        self.tx.as_deref_mut().ok_or(ReactError::Database)
    }
}

verus! {

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ReactionKind {
    Like,
    Relate,
    Learn,
}

#[derive(Debug)]
pub enum ReactError {
    Forbidden,
    Database,
}

// TRUSTED: sql::lock_role selects the identity row only when its kind is `kind` and it is
// enabled. The integration test covers members, administrators and disabled accounts.
#[verifier::external_body]
async fn lock_role(db: &mut ReactTx, uid: &str, kind: &str) -> (result: Result<Option<(String, bool)>, ReactError>)
    ensures
        assumed_lock_role(tx_view(old(db)), tx_view(final(db)), uid@, kind@, result),
{
    sql::lock_role(db.connection()?, uid, kind).await.map_err(log_failure)
}

// TRUSTED: sql::lock_public_post finds a row exactly when the post exists and is not hidden.
// The integration test covers hidden and deleted posts.
#[verifier::external_body]
async fn lock_public_post(db: &mut ReactTx, post: u128) -> (result: Result<bool, ReactError>)
    ensures
        assumed_lock_public_post(tx_view(old(db)), tx_view(final(db)), post, result),
{
    let found = sql::lock_public_post(db.connection()?, Uuid::from_u128(post))
        .await
        .map_err(log_failure)?;
    Ok(found.is_some())
}

// TRUSTED: sql::set_reaction inserts or deletes exactly the row named by post, member and
// kind. The integration test covers repeats, other members and other kinds.
#[verifier::external_body]
async fn set_reaction(
    db: &mut ReactTx,
    uid: &str,
    post: u128,
    kind: ReactionKind,
    selected: bool,
) -> (result: Result<(), ReactError>)
    ensures
        assumed_set_reaction(tx_view(old(db)), tx_view(final(db)), uid@, post, kind, selected, result),
{
    sql::set_reaction(db.connection()?, Uuid::from_u128(post), uid, kind.key(), selected)
        .await
        .map_err(log_failure)
}

// TRUSTED: commits once. A commit whose reply is lost is reported as an error, and this
// contract does not say whether PostgreSQL applied it.
#[verifier::external_body]
async fn commit(db: &mut ReactTx) -> (result: Result<(), ReactError>)
    ensures
        assumed_commit(tx_view(old(db)), tx_view(final(db)), result),
{
    let tx = db.tx.take().ok_or(ReactError::Database)?;
    sql::commit(tx, "react").await.map_err(|_| ReactError::Database)
}

/// Adds or removes one of the actor's reactions. `Ok(false)` means there is no public post.
///
/// Each `ensures` line names a theorem in `react_spec.rs`.
#[allow(clippy::question_mark)]
pub async fn react(
    db: &mut ReactTx,
    actor: &str,
    post: u128,
    kind: ReactionKind,
    selected: bool,
) -> (result: Result<bool, ReactError>)
    ensures
        non_member_changes_nothing(tx_view(old(db)), tx_view(final(db)), actor@, result),
        unpublished_post_changes_nothing(tx_view(old(db)), tx_view(final(db)), actor@, post, result),
        forbidden_means_non_member(tx_view(old(db)), actor@, result),
        not_found_means_unpublished(tx_view(old(db)), post, result),
        success_is_authorized_and_committed(tx_view(old(db)), tx_view(final(db)), actor@, post, result),
        success_adds_the_reaction(tx_view(old(db)), tx_view(final(db)), actor@, post, kind, selected, result),
        success_removes_the_reaction(tx_view(old(db)), tx_view(final(db)), actor@, post, kind, selected, result),
        success_keeps_roles_and_posts(tx_view(old(db)), tx_view(final(db)), result),
{
    proof {
        reveal_strlit("member");
        reveal_strlit("admin");
    }
    let required = api_policy::required_role(RestrictedOperation::React);
    let allowed = match lock_role(db, actor, required).await {
        Ok(Some(row)) => api_policy::has_enabled_role(row.0.as_str(), row.1, required),
        Ok(None) => false,
        Err(error) => return Err(error),
    };
    if !allowed {
        return Err(ReactError::Forbidden);
    }
    match lock_public_post(db, post).await {
        Ok(true) => {}
        Ok(false) => return Ok(false),
        Err(error) => return Err(error),
    }
    if let Err(error) = set_reaction(db, actor, post, kind, selected).await {
        return Err(error);
    }
    match commit(db).await {
        Ok(()) => Ok(true),
        Err(error) => Err(error),
    }
}

} // verus!
