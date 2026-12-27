//! `react` の形式仕様: 状態 + 入力 → 新しい状態 + 結果。何も実行しない。

// The ghost types exist in normal builds but only the verifier constructs them.
#![allow(dead_code)]

use vstd::prelude::*;

use crate::react::ReactionKind;

verus! {

/// `react` が読み書きする範囲のデータベースの状態
pub ghost struct State {
    /// UID → (区分, 有効)
    pub identities: Map<Seq<char>, (Seq<char>, bool)>,
    /// 公開中の投稿
    pub public_posts: Set<u128>,
    /// 付与済みのリアクション (投稿, UID, 種類)
    pub reactions: Set<(u128, Seq<char>, ReactionKind)>,
}

pub ghost struct Input {
    pub actor: Seq<char>,
    pub post: u128,
    pub kind: ReactionKind,
    pub selected: bool,
}

pub ghost enum Outcome {
    Forbidden,
    NotFound,
    Applied,
}

pub open spec fn is_member(state: State, actor: Seq<char>) -> bool {
    state.identities.contains_key(actor) && state.identities[actor] == ("member"@, true)
}

/// トランザクションから見える状態と、コミット済みかどうか
pub ghost struct TxView {
    pub state: State,
    pub committed: bool,
}

/// 仕様の本体
pub open spec fn transition(state: State, input: Input) -> (State, Outcome) {
    let key = (input.post, input.actor, input.kind);
    if !is_member(state, input.actor) {
        (state, Outcome::Forbidden)
    } else if !state.public_posts.contains(input.post) {
        (state, Outcome::NotFound)
    } else if input.selected {
        (State { reactions: state.reactions.insert(key), ..state }, Outcome::Applied)
    } else {
        (State { reactions: state.reactions.remove(key), ..state }, Outcome::Applied)
    }
}

/// 拒否された操作は状態を変えない
proof fn rejected_changes_nothing(state: State, input: Input)
    ensures
        transition(state, input).1 != Outcome::Applied ==> transition(state, input).0 == state,
{
}

/// 他人、別の投稿、別の種類のリアクションと、権限・公開状態は変わらない
proof fn only_the_named_reaction_changes(state: State, input: Input, other: (u128, Seq<char>, ReactionKind))
    requires
        other != (input.post, input.actor, input.kind),
    ensures
        transition(state, input).0.reactions.contains(other) == state.reactions.contains(other),
        transition(state, input).0.identities == state.identities,
        transition(state, input).0.public_posts == state.public_posts,
{
}

/// 同じ指定を再送しても状態は変わらない
proof fn repeating_is_idempotent(state: State, input: Input)
    ensures
        transition(transition(state, input).0, input).0 == transition(state, input).0,
{
    let once = transition(state, input).0;
    assert(transition(once, input).0.reactions =~= once.reactions);
}

} // verus!
