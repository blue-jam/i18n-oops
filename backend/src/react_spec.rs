//! `react` の仕様。上から順に、状態、定理、定理から導けること、信頼する仮定。何も実行しない。
//!
//! 定理は、呼び出し前の状態 `before`、呼び出し後の状態 `after`、入力、戻り値 `result` についての命題。
//! `react.rs` の本番コードがすべて満たすことを Verus が証明する。

// The ghost types exist in normal builds but only the verifier constructs them.
#![allow(dead_code)]

use vstd::prelude::*;

#[allow(unused_imports)] // Some names appear only in specifications.
use crate::react::{ReactError, ReactTx, ReactionKind};

verus! {

// ───────────────────────── 状態 ─────────────────────────

/// `react` が読み書きする範囲のデータベース
pub ghost struct State {
    /// UID → (区分, 有効)
    pub identities: Map<Seq<char>, (Seq<char>, bool)>,
    /// 公開中の投稿
    pub public_posts: Set<u128>,
    /// 付与済みのリアクション (投稿, UID, 種類)
    pub reactions: Set<(u128, Seq<char>, ReactionKind)>,
}

/// トランザクションから見える状態と、コミット済みかどうか
pub ghost struct TxView {
    pub state: State,
    pub committed: bool,
}

pub uninterp spec fn tx_view(tx: &ReactTx) -> TxView;

/// 有効な利用者
pub open spec fn is_member(state: State, uid: Seq<char>) -> bool {
    state.identities.contains_key(uid) && state.identities[uid] == ("member"@, true)
}

// ───────────────────────── 定理 ─────────────────────────

/// 有効な利用者でなければ、何も変わらず、成功もしない。
pub open spec fn non_member_changes_nothing(
    before: TxView,
    after: TxView,
    actor: Seq<char>,
    result: Result<bool, ReactError>,
) -> bool {
    !is_member(before.state, actor) ==> {
        &&& after == before
        &&& result matches Err(_)
    }
}

/// 利用者でも、投稿が公開中でなければ、何も変わらず、成功もしない。
pub open spec fn unpublished_post_changes_nothing(
    before: TxView,
    after: TxView,
    actor: Seq<char>,
    post: u128,
    result: Result<bool, ReactError>,
) -> bool {
    is_member(before.state, actor) && !before.state.public_posts.contains(post) ==> {
        &&& after == before
        &&& (result matches Ok(false) || result matches Err(ReactError::Database))
    }
}

/// `Forbidden` を返すのは、有効な利用者でないときだけ。
pub open spec fn forbidden_means_non_member(
    before: TxView,
    actor: Seq<char>,
    result: Result<bool, ReactError>,
) -> bool {
    result matches Err(ReactError::Forbidden) ==> !is_member(before.state, actor)
}

/// `Ok(false)` を返すのは、投稿が公開中でないときだけ。
pub open spec fn not_found_means_unpublished(
    before: TxView,
    post: u128,
    result: Result<bool, ReactError>,
) -> bool {
    result matches Ok(false) ==> !before.state.public_posts.contains(post)
}

/// 成功するのは利用者が公開中の投稿を指定したときだけで、成功したらコミット済み。
pub open spec fn success_is_authorized_and_committed(
    before: TxView,
    after: TxView,
    actor: Seq<char>,
    post: u128,
    result: Result<bool, ReactError>,
) -> bool {
    result matches Ok(true) ==> {
        &&& is_member(before.state, actor)
        &&& before.state.public_posts.contains(post)
        &&& after.committed
    }
}

/// 付与に成功したら、指定の1件が加わる。ほかのリアクションは変わらない。
pub open spec fn success_adds_the_reaction(
    before: TxView,
    after: TxView,
    actor: Seq<char>,
    post: u128,
    kind: ReactionKind,
    selected: bool,
    result: Result<bool, ReactError>,
) -> bool {
    result matches Ok(true) && selected
        ==> after.state.reactions == before.state.reactions.insert((post, actor, kind))
}

/// 取り消しに成功したら、指定の1件がなくなる。ほかのリアクションは変わらない。
pub open spec fn success_removes_the_reaction(
    before: TxView,
    after: TxView,
    actor: Seq<char>,
    post: u128,
    kind: ReactionKind,
    selected: bool,
    result: Result<bool, ReactError>,
) -> bool {
    result matches Ok(true) && !selected
        ==> after.state.reactions == before.state.reactions.remove((post, actor, kind))
}

/// 成功しても、ロールと投稿の公開状態は変わらない。
pub open spec fn success_keeps_roles_and_posts(
    before: TxView,
    after: TxView,
    result: Result<bool, ReactError>,
) -> bool {
    result matches Ok(true) ==> {
        &&& after.state.identities == before.state.identities
        &&& after.state.public_posts == before.state.public_posts
    }
}

// ──────────────────── 定理から導けること ────────────────────

/// 同じ指定で2回成功しても、2回目はリアクションを変えない。
proof fn repeating_changes_nothing(
    first: TxView,
    second: TxView,
    third: TxView,
    actor: Seq<char>,
    post: u128,
    kind: ReactionKind,
    selected: bool,
)
    requires
        success_adds_the_reaction(first, second, actor, post, kind, selected, Ok(true)),
        success_removes_the_reaction(first, second, actor, post, kind, selected, Ok(true)),
        success_adds_the_reaction(second, third, actor, post, kind, selected, Ok(true)),
        success_removes_the_reaction(second, third, actor, post, kind, selected, Ok(true)),
    ensures
        third.state.reactions == second.state.reactions,
{
    assert(third.state.reactions =~= second.state.reactions);
}

// ─────────────────────── 信頼する仮定 ───────────────────────
//
// SQL を呼ぶ関数についての仮定。Verus は証明せず、結合テストで確認する。
// あわせて、行ロックで読んだ事実はコミットまで変わらず、コミットしないトランザクションは
// 破棄されると仮定する。

/// ロールの行を返すならそれは保存された値で、返さないなら「指定の区分で有効」ではない。
pub open spec fn assumed_lock_role(
    before: TxView,
    after: TxView,
    uid: Seq<char>,
    kind: Seq<char>,
    result: Result<Option<(String, bool)>, ReactError>,
) -> bool {
    &&& after == before
    &&& match result {
        Ok(Some(row)) => before.state.identities.contains_key(uid)
            && before.state.identities[uid] == (row.0@, row.1),
        Ok(None) => !(before.state.identities.contains_key(uid)
            && before.state.identities[uid] == (kind, true)),
        Err(error) => error is Database,
    }
}

/// 公開中の投稿だけが見つかる。
pub open spec fn assumed_lock_public_post(
    before: TxView,
    after: TxView,
    post: u128,
    result: Result<bool, ReactError>,
) -> bool {
    &&& after == before
    &&& match result {
        Ok(found) => found == before.state.public_posts.contains(post),
        Err(error) => error is Database,
    }
}

/// 指定の1件だけを追加または削除する。コミットはしない。
pub open spec fn assumed_set_reaction(
    before: TxView,
    after: TxView,
    uid: Seq<char>,
    post: u128,
    kind: ReactionKind,
    selected: bool,
    result: Result<(), ReactError>,
) -> bool {
    &&& after.committed == before.committed
    &&& match result {
        Ok(()) => after.state == (State {
            reactions: if selected {
                before.state.reactions.insert((post, uid, kind))
            } else {
                before.state.reactions.remove((post, uid, kind))
            },
            ..before.state
        }),
        Err(error) => error is Database,
    }
}

/// 成功したらコミット済みになる。失敗したときに適用されたかは何も仮定しない。
pub open spec fn assumed_commit(
    before: TxView,
    after: TxView,
    result: Result<(), ReactError>,
) -> bool {
    &&& after.state == before.state
    &&& match result {
        Ok(()) => after.committed,
        Err(error) => error is Database,
    }
}

} // verus!
