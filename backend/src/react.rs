//! The `react` operation: its contract, the production code that meets it, and the database
//! operations the contract takes on trust.

use sqlx::{PgPool, Postgres, Transaction};
use uuid::Uuid;
use vstd::prelude::*;

use crate::api_policy::{self, RestrictedOperation};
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

/// What the transaction sees, and whether it has committed.
pub uninterp spec fn tx_view(tx: &ReactTx) -> crate::react_spec::TxView;

// TRUSTED: sql::lock_role selects the identity row only when its kind is `kind` and it is
// enabled. The integration test covers members, administrators and disabled accounts.
#[verifier::external_body]
async fn lock_role(db: &mut ReactTx, uid: &str, kind: &str) -> (result: Result<Option<(String, bool)>, ReactError>)
    ensures
        tx_view(final(db)) == tx_view(old(db)),
        match result {
            Ok(Some(row)) => tx_view(old(db)).state.identities.contains_key(uid@)
                && tx_view(old(db)).state.identities[uid@] == (row.0@, row.1),
            Ok(None) => !(tx_view(old(db)).state.identities.contains_key(uid@)
                && tx_view(old(db)).state.identities[uid@] == (kind@, true)),
            Err(error) => error is Database,
        },
{
    sql::lock_role(db.connection()?, uid, kind).await.map_err(log_failure)
}

// TRUSTED: sql::lock_public_post finds a row exactly when the post exists and is not hidden.
// The integration test covers hidden and deleted posts.
#[verifier::external_body]
async fn lock_public_post(db: &mut ReactTx, post: u128) -> (result: Result<bool, ReactError>)
    ensures
        tx_view(final(db)) == tx_view(old(db)),
        match result {
            Ok(found) => found == tx_view(old(db)).state.public_posts.contains(post),
            Err(error) => error is Database,
        },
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
        tx_view(final(db)).committed == tx_view(old(db)).committed,
        match result {
            Ok(()) => tx_view(final(db)).state == (crate::react_spec::State {
                reactions: if selected {
                    tx_view(old(db)).state.reactions.insert((post, uid@, kind))
                } else {
                    tx_view(old(db)).state.reactions.remove((post, uid@, kind))
                },
                ..tx_view(old(db)).state
            }),
            Err(error) => error is Database,
        },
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
        tx_view(final(db)).state == tx_view(old(db)).state,
        match result {
            Ok(()) => tx_view(final(db)).committed,
            Err(error) => error is Database,
        },
{
    let tx = db.tx.take().ok_or(ReactError::Database)?;
    sql::commit(tx, "react").await.map_err(|_| ReactError::Database)
}

/// Adds or removes one of the actor's reactions. `Ok(false)` means there is no public post.
///
/// Unless the database fails, the result and the state are those of `react_spec::transition`,
/// and the transaction commits exactly when the reaction was applied.
#[allow(clippy::question_mark)]
pub async fn react(
    db: &mut ReactTx,
    actor: &str,
    post: u128,
    kind: ReactionKind,
    selected: bool,
) -> (result: Result<bool, ReactError>)
    ensures
        ({
            let input = crate::react_spec::Input { actor: actor@, post, kind, selected };
            let (state, outcome) = crate::react_spec::transition(tx_view(old(db)).state, input);
            match result {
                Ok(true) => outcome == crate::react_spec::Outcome::Applied && tx_view(final(db)).state == state
                    && tx_view(final(db)).committed,
                Ok(false) => outcome == crate::react_spec::Outcome::NotFound && tx_view(final(db)).state == state
                    && tx_view(final(db)).committed == tx_view(old(db)).committed,
                Err(ReactError::Forbidden) => outcome == crate::react_spec::Outcome::Forbidden
                    && tx_view(final(db)).state == state
                    && tx_view(final(db)).committed == tx_view(old(db)).committed,
                // A failed operation may leave writes in the transaction. Dropping it discards them.
                Err(ReactError::Database) => true,
            }
        }),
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
