//! The `withdraw` operation: the production code and its database and Firebase calls. The
//! specification is in `withdraw_spec.rs`.

use std::time::{SystemTime, UNIX_EPOCH};

use futures_core::future::BoxFuture;
use sqlx::{PgPool, Postgres, Transaction};
use vstd::prelude::*;

use crate::api_policy::{self, Withdrawal};
use crate::sql;
#[cfg(verus_only)]
use crate::withdraw_spec::{
    assumed_begin, assumed_commit, assumed_delete_firebase_account, assumed_delete_local_account,
    assumed_deletion_available, assumed_finish_withdrawal, assumed_lock_account,
    assumed_lock_identity, assumed_now, assumed_withdrawal_marker,
    finished_withdrawal_changes_nothing, firebase_is_deleted_only_after_local_data,
    may_delete_firebase_account, member_data_is_erased_all_or_nothing,
    non_member_identity_changes_nothing, other_people_are_unaffected,
    pending_deletion_can_be_retried, stale_authentication_changes_nothing,
    success_deletes_the_firebase_account, success_is_recorded,
    unconfigured_deletion_changes_nothing, unknown_account_changes_nothing, world,
};

impl WithdrawWorld {
    /// `deletion` deletes one sign-in account once awaited and returns `true` when that account is
    /// gone. It is `None` when the identity provider isn't configured to delete accounts.
    pub fn new(pool: PgPool, deletion: Option<BoxFuture<'static, bool>>) -> Self {
        Self {
            pool,
            tx: None,
            deletion,
        }
    }

    fn connection(&mut self) -> Result<&mut sqlx::PgConnection, WithdrawError> {
        self.tx.as_deref_mut().ok_or(WithdrawError::Database)
    }
}

fn log_failure(error: sqlx::Error) -> WithdrawError {
    tracing::error!(%error, "Database operation failed");
    WithdrawError::Database
}

/// What one withdrawal can reach: the database and the deletion of one sign-in account.
pub struct WithdrawWorld {
    pool: PgPool,
    tx: Option<Transaction<'static, Postgres>>,
    deletion: Option<BoxFuture<'static, bool>>,
}

verus! {

#[derive(Debug)]
pub enum WithdrawError {
    ReauthenticationRequired,
    Unavailable,
    Forbidden,
    FirebaseDeletionPending,
    Database,
}

/// Erases the member's local data, then their sign-in account.
///
/// Each `ensures` line names a theorem in `withdraw_spec.rs`.
#[allow(clippy::question_mark)]
pub async fn withdraw(db: &mut WithdrawWorld, actor: &str, auth_time: u64) -> (result: Result<bool, WithdrawError>)
    ensures
        stale_authentication_changes_nothing(world(old(db)), world(final(db)), auth_time, result),
        unconfigured_deletion_changes_nothing(world(old(db)), world(final(db)), result),
        non_member_identity_changes_nothing(world(old(db)), world(final(db)), actor@, result),
        unknown_account_changes_nothing(world(old(db)), world(final(db)), actor@, result),
        member_data_is_erased_all_or_nothing(world(old(db)), world(final(db)), actor@),
        other_people_are_unaffected(world(old(db)), world(final(db)), actor@),
        firebase_is_deleted_only_after_local_data(world(old(db)), world(final(db)), actor@),
        success_is_recorded(world(final(db)), actor@, result),
        success_deletes_the_firebase_account(world(old(db)), world(final(db)), actor@, result),
        finished_withdrawal_changes_nothing(world(old(db)), world(final(db)), actor@),
        pending_deletion_can_be_retried(world(final(db)), actor@, result),
{
    proof {
        reveal_strlit("member");
    }
    let recent = match now(db) {
        Some(now) => api_policy::recent_authentication(now, auth_time),
        None => false,
    };
    if !recent {
        return Err(WithdrawError::ReauthenticationRequired);
    }
    if !deletion_available(db) {
        return Err(WithdrawError::Unavailable);
    }
    if let Err(error) = begin(db).await {
        return Err(error);
    }
    if let Err(error) = lock_account(db, actor).await {
        return Err(error);
    }
    let kind = match lock_identity(db, actor).await {
        Ok(kind) => kind,
        Err(error) => return Err(error),
    };
    let marker = if kind.is_none() {
        match withdrawal_marker(db, actor).await {
            Ok(marker) => marker,
            Err(error) => return Err(error),
        }
    } else {
        None
    };
    let action = match &kind {
        Some(kind) => api_policy::withdrawal_action(Some(kind.as_str()), marker),
        None => api_policy::withdrawal_action(None, marker),
    };
    match action {
        Withdrawal::DeleteLocalData => {
            if let Err(error) = delete_local_account(db, actor).await {
                return Err(error);
            }
        }
        Withdrawal::RetryFirebase => {}
        Withdrawal::AlreadyFinished => return Ok(true),
        Withdrawal::Reject => return Err(WithdrawError::Forbidden),
    }
    if let Err(error) = commit(db).await {
        return Err(error);
    }
    // The local deletion is committed before calling the provider. The withdrawal
    // marker blocks registration and lets the same user retry.
    if !delete_firebase_account(db, actor).await {
        return Err(WithdrawError::FirebaseDeletionPending);
    }
    if let Err(error) = finish_withdrawal(db, actor).await {
        return Err(error);
    }
    Ok(true)
}

// TRUSTED: reads the system clock.
#[verifier::external_body]
#[allow(unused_variables)] // Named only in the contract.
fn now(db: &mut WithdrawWorld) -> (result: Option<u64>)
    ensures
        assumed_now(world(old(db)), world(final(db)), result),
{
    Some(SystemTime::now().duration_since(UNIX_EPOCH).ok()?.as_secs())
}

// TRUSTED: asks the provider whether it is configured to delete accounts.
#[verifier::external_body]
fn deletion_available(db: &mut WithdrawWorld) -> (result: bool)
    ensures
        assumed_deletion_available(world(old(db)), world(final(db)), result),
{
    db.deletion.is_some()
}

// TRUSTED: begins a PostgreSQL transaction.
#[verifier::external_body]
async fn begin(db: &mut WithdrawWorld) -> (result: Result<(), WithdrawError>)
    ensures
        assumed_begin(world(old(db)), world(final(db)), result),
{
    db.tx = Some(db.pool.begin().await.map_err(log_failure)?);
    Ok(())
}

// TRUSTED: takes the advisory lock that registration and withdrawal of one UID share.
#[verifier::external_body]
async fn lock_account(db: &mut WithdrawWorld, actor: &str) -> (result: Result<(), WithdrawError>)
    ensures
        assumed_lock_account(world(old(db)), world(final(db)), result),
{
    sql::lock_account_changes(db.connection()?, actor).await.map_err(log_failure)
}

// TRUSTED: sql::lock_identity reads and locks the actor's identity row.
#[verifier::external_body]
async fn lock_identity(db: &mut WithdrawWorld, actor: &str) -> (result: Result<Option<String>, WithdrawError>)
    ensures
        assumed_lock_identity(world(old(db)), world(final(db)), actor@, result),
{
    sql::lock_identity(db.connection()?, actor).await.map_err(log_failure)
}

// TRUSTED: sql::withdrawal_marker reads the actor's withdrawal record.
#[verifier::external_body]
async fn withdrawal_marker(db: &mut WithdrawWorld, actor: &str) -> (result: Result<Option<bool>, WithdrawError>)
    ensures
        assumed_withdrawal_marker(world(old(db)), world(final(db)), actor@, result),
{
    sql::withdrawal_marker(db.connection()?, actor).await.map_err(log_failure)
}

// TRUSTED: sql::delete_local_account and the foreign keys in migrations/ erase the actor's rows.
// The integration test checks every table after a withdrawal.
#[verifier::external_body]
async fn delete_local_account(db: &mut WithdrawWorld, actor: &str) -> (result: Result<(), WithdrawError>)
    ensures
        assumed_delete_local_account(world(old(db)), world(final(db)), actor@, result),
{
    sql::delete_local_account(db.connection()?, actor).await.map_err(log_failure)
}

// TRUSTED: commits once and logs the outcome.
#[verifier::external_body]
async fn commit(db: &mut WithdrawWorld) -> (result: Result<(), WithdrawError>)
    ensures
        assumed_commit(world(old(db)), world(final(db)), result),
{
    let tx = db.tx.take().ok_or(WithdrawError::Database)?;
    sql::commit(tx, "withdraw").await.map_err(|_| WithdrawError::Database)
}

// TRUSTED: the handle's deletion was built from the actor's own token, and deletes only its owner.
#[verifier::external_body]
#[allow(unused_variables)] // Named only in the contract.
async fn delete_firebase_account(db: &mut WithdrawWorld, actor: &str) -> (deleted: bool)
    requires
        may_delete_firebase_account(world(old(db)), actor@),
    ensures
        assumed_delete_firebase_account(world(old(db)), world(final(db)), actor@, deleted),
{
    match db.deletion.take() {
        Some(deletion) => deletion.await,
        None => false,
    }
}

// TRUSTED: sql::finish_withdrawal marks the actor's record as finished in its own statement.
#[verifier::external_body]
async fn finish_withdrawal(db: &mut WithdrawWorld, actor: &str) -> (result: Result<(), WithdrawError>)
    ensures
        assumed_finish_withdrawal(world(old(db)), world(final(db)), actor@, result),
{
    let recorded = sql::finish_withdrawal(&db.pool, actor)
        .await
        .map_err(|error| {
            tracing::error!(%error, "Could not commit Firebase deletion record");
            WithdrawError::Database
        })?;
    tracing::info!(recorded, "Committed Firebase deletion record");
    Ok(())
}

} // verus!
