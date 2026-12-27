//! タグ申請の契約。何も実行しない。`react` の仕様は `react_spec.rs`。
//!
//! 契約の読み方は `accounts_spec.rs` と同じ。

#![allow(dead_code)]

use vstd::prelude::*;

#[allow(unused_imports)] // Some names appear only in specifications.
use crate::{
    community::TagDecision,
    db::ApiError,
    models::TagRequest,
    state::{Data, TagRequestRow},
};
#[cfg(verus_only)]
use crate::{
    input::{short_text_ok, trim_of},
    moderation_spec::{has_tag_room, name_taken, tag_added, valid_tag_names},
    state::{is_admin, is_member},
};

verus! {

pub open spec fn valid_request(name: Seq<char>, reason: Seq<char>) -> bool {
    short_text_ok(trim_of(name), 80, 256) && short_text_ok(trim_of(reason), 1_000, 4_096)
}

/// 利用者の未処理の申請
pub open spec fn open_requests_of(data: Data, actor: Seq<char>) -> Set<u128> {
    data.tag_requests.dom().filter(|id: u128|
        data.tag_requests[id].member == Some(actor) && data.tag_requests[id].resolution is None)
}

pub open spec fn request_added(
    before: Data,
    after: Data,
    actor: Seq<char>,
    name: Seq<char>,
    category: Seq<char>,
    reason: Seq<char>,
) -> bool {
    exists|id: u128| !before.tag_requests.contains_key(id) && after == (Data {
        tag_requests: #[trigger] before.tag_requests.insert(id, TagRequestRow {
            member: Some(actor), name, category, reason, resolution: None, tag: None,
        }),
        ..before
    })
}

/// 未処理が5件未満の利用者だけが、申請を1件加える。
pub open spec fn request_tag_contract(
    before: Data,
    after: Data,
    actor: Seq<char>,
    name: Seq<char>,
    category: Seq<char>,
    reason: Seq<char>,
    result: Result<bool, ApiError>,
) -> bool {
    let under_limit = open_requests_of(before, actor).len() < 5;
    let allowed = is_member(before, actor) && valid_request(name, reason) && under_limit;
    let added = request_added(before, after, actor, trim_of(name), category, trim_of(reason));
    match result {
        Ok(done) => done && allowed && added,
        Err(ApiError::Forbidden) => !is_member(before, actor) && after == before,
        Err(ApiError::InvalidTagRequest) => !valid_request(name, reason) && after == before,
        Err(ApiError::TagRequestLimit) => !under_limit && after == before,
        Err(ApiError::Database) => after == before || allowed && added,
        Err(_) => false,
    }
}

pub open spec fn tag_requests_contract(data: Data, actor: Seq<char>, result: Result<Vec<TagRequest>, ApiError>) -> bool {
    match result {
        Ok(_) => is_admin(data, actor),
        Err(ApiError::Forbidden) => !is_admin(data, actor),
        Err(error) => error == ApiError::Database,
    }
}

pub open spec fn open_request(data: Data, id: u128) -> bool {
    data.tag_requests.contains_key(id) && data.tag_requests[id].resolution is None
}

pub open spec fn request_resolved(data: Data, id: u128, resolution: Seq<char>, tag: Option<u128>) -> Data {
    Data {
        tag_requests: data.tag_requests.insert(id, TagRequestRow {
            resolution: Some(resolution), tag, ..data.tag_requests[id]
        }),
        ..data
    }
}

/// 承認は分類を引き継ぐタグを作り、統合は既存のタグを指し、却下はタグを変えない。
pub open spec fn reviewed(before: Data, after: Data, id: u128, decision: TagDecision) -> bool {
    match decision {
        TagDecision::Approve(ja, en) => {
            let (ja, en) = (trim_of(ja@), trim_of(en@));
            &&& valid_tag_names(ja, en)
            &&& has_tag_room(before)
            &&& !name_taken(before, ja, en, None)
            &&& exists|tag: u128, added: Data|
                #[trigger] tag_added(before, added, tag, ja, en, before.tag_requests[id].category)
                    && after == #[trigger] request_resolved(added, id, "approved"@, Some(tag))
        },
        TagDecision::Merge(tag) => before.tags.contains_key(tag)
            && after == request_resolved(before, id, "merged"@, Some(tag)),
        TagDecision::Reject(confirmed) => confirmed
            && after == request_resolved(before, id, "rejected"@, None),
    }
}

/// 有効な管理者が、未処理の申請を1回だけ確定する。
pub open spec fn review_tag_contract(
    before: Data,
    after: Data,
    actor: Seq<char>,
    id: u128,
    decision: TagDecision,
    result: Result<bool, ApiError>,
) -> bool {
    let allowed = is_admin(before, actor) && open_request(before, id);
    match result {
        Ok(true) => allowed && reviewed(before, after, id, decision),
        Ok(false) => is_admin(before, actor) && !open_request(before, id) && after == before,
        Err(ApiError::Forbidden) => !is_admin(before, actor) && after == before,
        Err(ApiError::InvalidTag) | Err(ApiError::TagExists) | Err(ApiError::TagLimit)
        | Err(ApiError::InvalidTagRequest) => after == before,
        Err(ApiError::Database) => after == before || allowed && reviewed(before, after, id, decision),
        Err(_) => false,
    }
}

} // verus!
