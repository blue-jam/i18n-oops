//! `withdraw` の仕様。上から順に、状態、定理、定理から導けること、信頼する仮定。何も実行しない。
//!
//! 定理は、呼び出し前の状態 `before`、呼び出し後の状態 `after`、本人の UID `actor`、戻り値
//! `result` についての命題。`withdraw.rs` の本番コードがすべて満たすことを Verus が証明する。
//! データベースの定理は、コミット済みの内容 `db` について述べる。

// The ghost types exist in normal builds but only the verifier constructs them.
#![allow(dead_code)]

use vstd::prelude::*;

#[allow(unused_imports)] // Some names appear only in specifications.
use crate::{
    react::ReactionKind,
    withdraw::{WithdrawError, WithdrawWorld},
};

verus! {

// ───────────────────────── 状態 ─────────────────────────

/// 退会が読み書きするテーブル
pub ghost struct Data {
    /// UID → 区分（"member" / "admin" など）
    pub identities: Map<Seq<char>, Seq<char>>,
    /// プロフィールのある UID
    pub profiles: Set<Seq<char>>,
    /// 投稿 → 所有者の UID
    pub posts: Map<u128, Seq<char>>,
    /// 画像 → 投稿
    pub images: Map<u128, u128>,
    /// (投稿, タグ)
    pub post_tags: Set<(u128, u128)>,
    /// (投稿, 言語)
    pub translations: Set<(u128, Seq<char>)>,
    /// (投稿, UID, 種類)
    pub reactions: Set<(u128, Seq<char>, ReactionKind)>,
    /// 通報 → (投稿, 通報者の UID)
    pub reports: Map<u128, (u128, Option<Seq<char>>)>,
    /// タグ申請 → 申請者の UID
    pub tag_requests: Map<u128, Option<Seq<char>>>,
    /// 1日の投稿数の記録がある UID
    pub daily_posts: Set<Seq<char>>,
    /// 1日の翻訳依頼数の記録がある UID
    pub daily_translations: Set<Seq<char>>,
    /// 1日の通報数の記録がある UID
    pub daily_reports: Set<Seq<char>>,
    /// 退会記録: UID → Firebase の削除が完了したか
    pub withdrawals: Map<Seq<char>, bool>,
}

pub ghost struct World {
    /// コミット済みの内容
    pub db: Data,
    /// トランザクションから見える内容
    pub pending: Data,
    /// 現在時刻（UNIX 秒）
    pub now: u64,
    /// Firebase のアカウント削除が設定されているか
    pub deletion_configured: bool,
    /// Firebase にアカウントがある UID
    pub firebase: Set<Seq<char>>,
}

pub uninterp spec fn world(handle: &WithdrawWorld) -> World;

/// 再認証から5分以内（未来の時刻は不可）
pub open spec fn recently_authenticated(now: u64, auth_time: u64) -> bool {
    auth_time <= now && now - auth_time <= 300
}

/// アプリ内に本人のアカウントと本人に紐づくデータが残っていない。
/// `before` は、どの投稿が本人のものだったかを指すために使う。
pub open spec fn has_nothing_of(before: Data, after: Data, actor: Seq<char>) -> bool {
    &&& !after.identities.contains_key(actor)
    &&& !after.profiles.contains(actor)
    &&& forall|post: u128| #[trigger] after.posts.contains_key(post) ==> after.posts[post] != actor
    &&& forall|image: u128| #[trigger] after.images.contains_key(image)
        && before.posts.contains_key(after.images[image])
        ==> before.posts[after.images[image]] != actor
    &&& forall|row: (u128, u128)| #[trigger] after.post_tags.contains(row)
        && before.posts.contains_key(row.0) ==> before.posts[row.0] != actor
    &&& forall|row: (u128, Seq<char>)| #[trigger] after.translations.contains(row)
        && before.posts.contains_key(row.0) ==> before.posts[row.0] != actor
    &&& forall|row: (u128, Seq<char>, ReactionKind)| #[trigger] after.reactions.contains(row)
        ==> row.1 != actor
    &&& forall|report: u128| #[trigger] after.reports.contains_key(report)
        ==> after.reports[report].1 != Some(actor)
    &&& forall|request: u128| #[trigger] after.tag_requests.contains_key(request)
        ==> after.tag_requests[request] != Some(actor)
    &&& !after.daily_posts.contains(actor)
    &&& !after.daily_translations.contains(actor)
    &&& !after.daily_reports.contains(actor)
}

// ───────────────────────── 定理 ─────────────────────────

/// 5分以内に再認証していなければ、何も変わらず、再認証を求める。
pub open spec fn stale_authentication_changes_nothing(
    before: World,
    after: World,
    auth_time: u64,
    result: Result<bool, WithdrawError>,
) -> bool {
    !recently_authenticated(before.now, auth_time) ==> {
        &&& after.db == before.db
        &&& after.firebase == before.firebase
        &&& result matches Err(WithdrawError::ReauthenticationRequired)
    }
}

/// Firebase の削除が設定されていなければ、何も変わらない。
pub open spec fn unconfigured_deletion_changes_nothing(
    before: World,
    after: World,
    result: Result<bool, WithdrawError>,
) -> bool {
    !before.deletion_configured ==> {
        &&& after.db == before.db
        &&& after.firebase == before.firebase
        &&& result matches Err(_)
    }
}

/// 利用者以外（管理者など）は退会できない。
pub open spec fn non_member_identity_changes_nothing(
    before: World,
    after: World,
    actor: Seq<char>,
    result: Result<bool, WithdrawError>,
) -> bool {
    before.db.identities.contains_key(actor) && before.db.identities[actor] != "member"@ ==> {
        &&& after.db == before.db
        &&& after.firebase == before.firebase
        &&& result matches Err(_)
    }
}

/// 登録も退会記録もない UID では、何も変わらない。
pub open spec fn unknown_account_changes_nothing(
    before: World,
    after: World,
    actor: Seq<char>,
    result: Result<bool, WithdrawError>,
) -> bool {
    !before.db.identities.contains_key(actor) && !before.db.withdrawals.contains_key(actor) ==> {
        &&& after.db == before.db
        &&& after.firebase == before.firebase
        &&& result matches Err(_)
    }
}

/// 本人のデータは、全部消えるか、まったく変わらないかのどちらか。DB の失敗時も同じ。
/// 無効化された利用者も対象になる。
pub open spec fn member_data_is_erased_all_or_nothing(
    before: World,
    after: World,
    actor: Seq<char>,
) -> bool {
    before.db.identities.contains_key(actor) ==> {
        ||| after.db == before.db
        ||| has_nothing_of(before.db, after.db, actor) && after.db.withdrawals.contains_key(actor)
    }
}

/// 他人の投稿とその画像・タグ・翻訳は変わらない。
pub open spec fn others_posts_are_untouched(before: Data, after: Data, actor: Seq<char>) -> bool {
    &&& forall|post: u128| #[trigger] before.posts.contains_key(post) && before.posts[post] != actor
        ==> after.posts.contains_key(post) && after.posts[post] == before.posts[post]
    &&& forall|image: u128| #[trigger] before.images.contains_key(image)
        && before.posts.contains_key(before.images[image])
        && before.posts[before.images[image]] != actor
        ==> after.images.contains_key(image) && after.images[image] == before.images[image]
    &&& forall|row: (u128, u128)| #[trigger] before.post_tags.contains(row)
        && before.posts.contains_key(row.0) && before.posts[row.0] != actor
        ==> after.post_tags.contains(row)
    &&& forall|row: (u128, Seq<char>)| #[trigger] before.translations.contains(row)
        && before.posts.contains_key(row.0) && before.posts[row.0] != actor
        ==> after.translations.contains(row)
}

/// 他人のアカウント、他人の投稿への他人のリアクション、他人の投稿への通報は残る。
/// 通報で変わりうるのは、本人が通報者の欄が空になることだけ。
pub open spec fn others_records_are_kept(before: Data, after: Data, actor: Seq<char>) -> bool {
    &&& forall|uid: Seq<char>| #[trigger] before.identities.contains_key(uid) && uid != actor
        ==> after.identities.contains_key(uid) && after.identities[uid] == before.identities[uid]
    &&& forall|uid: Seq<char>| #[trigger] before.profiles.contains(uid) && uid != actor
        ==> after.profiles.contains(uid)
    &&& forall|row: (u128, Seq<char>, ReactionKind)| #[trigger] before.reactions.contains(row)
        && row.1 != actor && before.posts.contains_key(row.0) && before.posts[row.0] != actor
        ==> after.reactions.contains(row)
    &&& forall|report: u128| #[trigger] before.reports.contains_key(report)
        && before.posts.contains_key(before.reports[report].0)
        && before.posts[before.reports[report].0] != actor
        ==> {
            &&& after.reports.contains_key(report)
            &&& after.reports[report].0 == before.reports[report].0
            &&& after.reports[report].1 == before.reports[report].1 || (before.reports[report].1
                == Some(actor) && after.reports[report].1 is None)
        }
}

/// 失敗を含むどの結果でも、他人のものは変わらない。
pub open spec fn other_people_are_unaffected(before: World, after: World, actor: Seq<char>) -> bool {
    &&& after.db == before.db || {
        &&& others_posts_are_untouched(before.db, after.db, actor)
        &&& others_records_are_kept(before.db, after.db, actor)
    }
    &&& forall|uid: Seq<char>| uid != actor ==> {
        &&& (#[trigger] after.db.withdrawals.contains_key(uid)
            <==> before.db.withdrawals.contains_key(uid))
        &&& before.db.withdrawals.contains_key(uid)
            ==> after.db.withdrawals[uid] == before.db.withdrawals[uid]
    }
    &&& forall|uid: Seq<char>| uid != actor
        ==> (#[trigger] after.firebase.contains(uid) <==> before.firebase.contains(uid))
}

/// Firebase のアカウントが消えるのは、アプリ内の本人が消え、退会記録が残ってから。
pub open spec fn firebase_is_deleted_only_after_local_data(
    before: World,
    after: World,
    actor: Seq<char>,
) -> bool {
    before.firebase.contains(actor) && !after.firebase.contains(actor) ==> {
        &&& !after.db.identities.contains_key(actor)
        &&& after.db.withdrawals.contains_key(actor)
    }
}

/// 成功は `Ok(true)` だけで、そのとき本人はアプリになく、完了の記録がある。
pub open spec fn success_is_recorded(
    after: World,
    actor: Seq<char>,
    result: Result<bool, WithdrawError>,
) -> bool {
    result matches Ok(done) ==> {
        &&& done
        &&& !after.db.identities.contains_key(actor)
        &&& after.db.withdrawals.contains_key(actor)
        &&& after.db.withdrawals[actor]
    }
}

/// 完了の記録がまだない状態で成功したら、Firebase のアカウントは消えている。
pub open spec fn success_deletes_the_firebase_account(
    before: World,
    after: World,
    actor: Seq<char>,
    result: Result<bool, WithdrawError>,
) -> bool {
    result matches Ok(true)
        && !(before.db.withdrawals.contains_key(actor) && before.db.withdrawals[actor])
        ==> !after.firebase.contains(actor)
}

/// 完了済みの退会をもう一度呼んでも、何も変わらない。
pub open spec fn finished_withdrawal_changes_nothing(
    before: World,
    after: World,
    actor: Seq<char>,
) -> bool {
    !before.db.identities.contains_key(actor) && before.db.withdrawals.contains_key(actor)
        && before.db.withdrawals[actor] ==> {
        &&& after.db == before.db
        &&& after.firebase == before.firebase
    }
}

/// Firebase の削除が保留になったら、再試行できる状態が残る。
pub open spec fn pending_deletion_can_be_retried(
    after: World,
    actor: Seq<char>,
    result: Result<bool, WithdrawError>,
) -> bool {
    result matches Err(WithdrawError::FirebaseDeletionPending) ==> {
        &&& !after.db.identities.contains_key(actor)
        &&& after.db.withdrawals.contains_key(actor)
    }
}

// ──────────────────── 定理から導けること ────────────────────

/// 一度成功したあとにもう一度呼んでも、DB も Firebase も変わらない。
proof fn a_second_withdrawal_changes_nothing(
    first: World,
    second: World,
    third: World,
    actor: Seq<char>,
)
    requires
        success_is_recorded(second, actor, Ok(true)),
        finished_withdrawal_changes_nothing(second, third, actor),
    ensures
        third.db == second.db,
        third.firebase == second.firebase,
{
}

// ─────────────────────── 信頼する仮定 ───────────────────────
//
// SQL と Firebase を呼ぶ関数についての仮定。Verus は証明せず、結合テストで確認する。
// あわせて次も仮定する。
// - アカウントのロックにより、本人の行はコミットまでほかの操作で変わらない。
// - 呼び出し中のほかの操作は、この状態に書かれた本人の内容を変えない。
// - 渡されるトークンと認証時刻は、`actor` 本人のもの。

/// 時計と設定を読むだけで、何も変えない。
pub open spec fn assumed_now(before: World, after: World, result: Option<u64>) -> bool {
    &&& after == before
    &&& result matches Some(now) ==> now == before.now
}

pub open spec fn assumed_deletion_available(before: World, after: World, result: bool) -> bool {
    &&& after == before
    &&& result == before.deletion_configured
}

/// トランザクションは、コミット済みの内容から始まる。
pub open spec fn assumed_begin(
    before: World,
    after: World,
    result: Result<(), WithdrawError>,
) -> bool {
    &&& after == World { pending: after.pending, ..before }
    &&& match result {
        Ok(()) => after.pending == before.db,
        Err(error) => error is Database,
    }
}

/// ロックと読み取りは、状態を変えない。
pub open spec fn assumed_lock_account(
    before: World,
    after: World,
    result: Result<(), WithdrawError>,
) -> bool {
    &&& after == before
    &&& result matches Err(error) ==> error is Database
}

pub open spec fn assumed_lock_identity(
    before: World,
    after: World,
    actor: Seq<char>,
    result: Result<Option<String>, WithdrawError>,
) -> bool {
    &&& after == before
    &&& match result {
        Ok(Some(kind)) => before.pending.identities.contains_key(actor)
            && before.pending.identities[actor] == kind@,
        Ok(None) => !before.pending.identities.contains_key(actor),
        Err(error) => error is Database,
    }
}

pub open spec fn assumed_withdrawal_marker(
    before: World,
    after: World,
    actor: Seq<char>,
    result: Result<Option<bool>, WithdrawError>,
) -> bool {
    &&& after == before
    &&& match result {
        Ok(Some(done)) => before.pending.withdrawals.contains_key(actor)
            && before.pending.withdrawals[actor] == done,
        Ok(None) => !before.pending.withdrawals.contains_key(actor),
        Err(error) => error is Database,
    }
}

/// SQL の削除と外部キーの連鎖が、本人のものを消し、他人のものを残して、未完了の退会記録を作る。
pub open spec fn assumed_delete_local_account(
    before: World,
    after: World,
    actor: Seq<char>,
    result: Result<(), WithdrawError>,
) -> bool {
    &&& after == World { pending: after.pending, ..before }
    &&& match result {
        Ok(()) => {
            &&& has_nothing_of(before.pending, after.pending, actor)
            &&& others_posts_are_untouched(before.pending, after.pending, actor)
            &&& others_records_are_kept(before.pending, after.pending, actor)
            &&& after.pending.withdrawals == before.pending.withdrawals.insert(actor, false)
        }
        Err(error) => error is Database,
    }
}

/// 成功すれば反映される。失敗の応答でも、反映されたかどうかは分からない。
pub open spec fn assumed_commit(
    before: World,
    after: World,
    result: Result<(), WithdrawError>,
) -> bool {
    &&& after == World { db: after.db, ..before }
    &&& match result {
        Ok(()) => after.db == before.pending,
        Err(error) => error is Database && (after.db == before.db || after.db == before.pending),
    }
}

/// Firebase を消してよいのは、アプリ内の本人が消え、退会記録がコミットされたあと。
pub open spec fn may_delete_firebase_account(state: World, actor: Seq<char>) -> bool {
    &&& !state.db.identities.contains_key(actor)
    &&& state.db.withdrawals.contains_key(actor)
}

/// `true` なら本人のアカウントは消えている。`false` は、消えたかどうかが分からない。
pub open spec fn assumed_delete_firebase_account(
    before: World,
    after: World,
    actor: Seq<char>,
    deleted: bool,
) -> bool {
    &&& after == World { firebase: after.firebase, ..before }
    &&& deleted ==> !after.firebase.contains(actor)
    &&& forall|uid: Seq<char>| uid != actor
        ==> (#[trigger] after.firebase.contains(uid) <==> before.firebase.contains(uid))
}

/// 退会記録に完了を書く。ほかは変えない。
pub open spec fn assumed_finish_withdrawal(
    before: World,
    after: World,
    actor: Seq<char>,
    result: Result<(), WithdrawError>,
) -> bool {
    let done = Data { withdrawals: before.db.withdrawals.insert(actor, true), ..before.db };
    &&& after == World { db: after.db, ..before }
    &&& match result {
        Ok(()) => before.db.withdrawals.contains_key(actor) ==> after.db == done,
        Err(error) => error is Database && (after.db == before.db || after.db == done),
    }
}

} // verus!
