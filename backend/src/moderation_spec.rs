//! 通報・非表示・基本タグ・問い合わせの契約。何も実行しない。
//!
//! 契約の読み方は `accounts_spec.rs` と同じ。

#![allow(dead_code)]

use vstd::prelude::*;

#[cfg(verus_only)]
use crate::{
    api_policy_spec::valid_inquiry_address_spec,
    input::{bytes_of, short_text_ok, trim_of},
    models::{inquiry_reviewed_spec, report_hidden_spec, report_reviewed_spec},
    state::{daily_count, is_admin, is_member, is_public},
};
#[allow(unused_imports)] // Some names appear only in specifications.
use crate::{
    db::ApiError,
    models::{Inquiry, Report, Tag},
    state::{Data, InquiryRow, ReportRow, TagRow},
};

verus! {

// ───────────────────────── 読み取り ─────────────────────────

/// 有効な管理者だけが、未対応で公開中の投稿への通報を読める。
pub open spec fn reports_contract(data: Data, actor: Seq<char>, result: Result<Vec<Report>, ApiError>) -> bool {
    match result {
        Ok(reports) => is_admin(data, actor) && forall|i: int| 0 <= i < reports@.len()
            ==> !report_reviewed_spec(&#[trigger] reports@[i]) && !report_hidden_spec(&reports@[i]),
        Err(ApiError::Forbidden) => !is_admin(data, actor),
        Err(error) => error == ApiError::Database,
    }
}

/// 有効な管理者だけが、未対応の問い合わせを読める。
pub open spec fn inquiries_contract(data: Data, actor: Seq<char>, result: Result<Vec<Inquiry>, ApiError>) -> bool {
    match result {
        Ok(inquiries) => is_admin(data, actor) && forall|i: int| 0 <= i < inquiries@.len()
            ==> !inquiry_reviewed_spec(&#[trigger] inquiries@[i]),
        Err(ApiError::Forbidden) => !is_admin(data, actor),
        Err(error) => error == ApiError::Database,
    }
}

// ───────────────────────── 通報と非表示 ─────────────────────────

pub open spec fn reported_by(data: Data, post: u128, reporter: Seq<char>) -> bool {
    exists|report: u128| #[trigger] data.reports.contains_key(report)
        && data.reports[report].post == post && data.reports[report].reporter == Some(reporter)
}

/// 今日の通報の枠が残っている
pub open spec fn has_report_slot(data: Data, reporter: Seq<char>) -> bool {
    0 <= daily_count(data.daily_reports, reporter) < data.daily_report_limit
}

/// 同じ利用者の通報が残っていれば何も変えず、なければ1件だけ加えて枠を1つ使う。
pub open spec fn report_recorded(before: Data, after: Data, post: u128, reporter: Seq<char>, reason: Seq<char>) -> bool {
    if reported_by(before, post, reporter) {
        after == before
    } else {
        exists|report: u128| !before.reports.contains_key(report) && after == (Data {
            reports: #[trigger] before.reports.insert(
                report,
                ReportRow { post, reporter: Some(reporter), reason, reviewed: false },
            ),
            daily_reports: before.daily_reports.insert(reporter, daily_count(before.daily_reports, reporter) + 1),
            ..before
        })
    }
}

pub open spec fn report_post_contract(
    before: Data,
    after: Data,
    actor: Seq<char>,
    post: u128,
    reason: Seq<char>,
    result: Result<bool, ApiError>,
) -> bool {
    let valid = short_text_ok(trim_of(reason), 500, 4_096);
    let allowed = valid && is_member(before, actor) && is_public(before, post)
        && (reported_by(before, post, actor) || has_report_slot(before, actor));
    match result {
        Ok(true) => allowed && report_recorded(before, after, post, actor, trim_of(reason)),
        Ok(false) => is_member(before, actor) && !is_public(before, post) && after == before,
        Err(ApiError::InvalidReport) => !valid && after == before,
        Err(ApiError::Forbidden) => !is_member(before, actor) && after == before,
        Err(ApiError::ReportDailyLimit) => valid && is_member(before, actor) && is_public(before, post)
            && !reported_by(before, post, actor) && !has_report_slot(before, actor) && after == before,
        Err(ApiError::Database) => after == before
            || allowed && report_recorded(before, after, post, actor, trim_of(reason)),
        Err(_) => false,
    }
}

/// 非表示、その投稿の通報の終了、監査記録1件を同時に保存した状態
pub open spec fn hidden_by(data: Data, actor: Seq<char>, post: u128) -> Data {
    Data {
        posts: data.posts.insert(post, crate::state::PostRow { hidden: true, ..data.posts[post] }),
        reports: data.reports.map_values(|row: ReportRow|
            if row.post == post { ReportRow { reviewed: true, ..row } } else { row }),
        actions: data.actions.push((actor, post, "hide"@)),
        ..data
    }
}

pub open spec fn hide_post_contract(
    before: Data,
    after: Data,
    actor: Seq<char>,
    post: u128,
    result: Result<bool, ApiError>,
) -> bool {
    let allowed = is_admin(before, actor) && is_public(before, post);
    match result {
        Ok(true) => allowed && after == hidden_by(before, actor, post),
        Ok(false) => is_admin(before, actor) && !is_public(before, post) && after == before,
        Err(ApiError::Forbidden) => !is_admin(before, actor) && after == before,
        Err(ApiError::Database) => after == before || allowed && after == hidden_by(before, actor, post),
        Err(_) => false,
    }
}

pub open spec fn open_report(data: Data, report: u128) -> bool {
    data.reports.contains_key(report) && !data.reports[report].reviewed
}

/// 通報を確認済みにして監査記録を1件残した状態。投稿の公開状態は変えない。
pub open spec fn dismissed(data: Data, actor: Seq<char>, report: u128) -> Data {
    Data {
        reports: data.reports.insert(report, ReportRow { reviewed: true, ..data.reports[report] }),
        actions: data.actions.push((actor, data.reports[report].post, "dismiss_report"@)),
        ..data
    }
}

pub open spec fn dismiss_report_contract(
    before: Data,
    after: Data,
    actor: Seq<char>,
    report: u128,
    result: Result<bool, ApiError>,
) -> bool {
    let allowed = is_admin(before, actor) && open_report(before, report);
    match result {
        Ok(true) => allowed && after == dismissed(before, actor, report),
        Ok(false) => is_admin(before, actor) && !open_report(before, report) && after == before,
        Err(ApiError::Forbidden) => !is_admin(before, actor) && after == before,
        Err(ApiError::Database) => after == before || allowed && after == dismissed(before, actor, report),
        Err(_) => false,
    }
}

// ───────────────────────── 基本タグ ─────────────────────────

pub open spec fn valid_tag_names(ja: Seq<char>, en: Seq<char>) -> bool {
    short_text_ok(ja, 50, 256) && short_text_ok(en, 50, 256)
}

/// `except` 以外のタグが同じ言語で同じ名前を使っている
pub open spec fn name_taken(data: Data, ja: Seq<char>, en: Seq<char>, except: Option<u128>) -> bool {
    exists|tag: u128| #[trigger] data.tags.contains_key(tag) && Some(tag) != except
        && (data.tags[tag].ja == ja || data.tags[tag].en == en)
}

pub open spec fn has_tag_room(data: Data) -> bool {
    data.tags.len() < 100
}

/// 新しいタグを1件だけ加えた状態
pub open spec fn tag_added(before: Data, after: Data, tag: u128, ja: Seq<char>, en: Seq<char>, category: Seq<char>) -> bool {
    !before.tags.contains_key(tag) && after == (Data {
        tags: before.tags.insert(tag, TagRow { ja, en, category }),
        ..before
    })
}

/// 改名。IDと分類は維持する。
pub open spec fn tag_renamed(data: Data, tag: u128, ja: Seq<char>, en: Seq<char>) -> Data {
    Data { tags: data.tags.insert(tag, TagRow { ja, en, ..data.tags[tag] }), ..data }
}

pub open spec fn save_tag_effect(
    before: Data,
    after: Data,
    id: Option<u128>,
    ja: Seq<char>,
    en: Seq<char>,
) -> bool {
    match id {
        Some(tag) => before.tags.contains_key(tag) && !name_taken(before, ja, en, id)
            && after == tag_renamed(before, tag, ja, en),
        None => has_tag_room(before) && !name_taken(before, ja, en, None)
            && exists|tag: u128| #[trigger] tag_added(before, after, tag, ja, en, "issue"@),
    }
}

pub open spec fn save_tag_contract(
    before: Data,
    after: Data,
    actor: Seq<char>,
    id: Option<u128>,
    name_ja: Seq<char>,
    name_en: Seq<char>,
    result: Result<Tag, ApiError>,
) -> bool {
    let ja = trim_of(name_ja);
    let en = trim_of(name_en);
    let allowed = is_admin(before, actor) && valid_tag_names(ja, en);
    match result {
        Ok(_) => allowed && save_tag_effect(before, after, id, ja, en),
        Err(ApiError::Forbidden) => !is_admin(before, actor) && after == before,
        Err(ApiError::InvalidTag) => after == before && (!valid_tag_names(ja, en)
            || (id is Some && !before.tags.contains_key(id->0))),
        Err(ApiError::TagExists) => after == before && name_taken(before, ja, en, id),
        Err(ApiError::TagLimit) => after == before && id is None && !has_tag_room(before),
        Err(ApiError::Database) => after == before || allowed && save_tag_effect(before, after, id, ja, en),
        Err(_) => false,
    }
}

// ───────────────────────── 問い合わせ ─────────────────────────

pub open spec fn valid_inquiry(reply_to: Seq<char>, body: Seq<char>) -> bool {
    &&& exists|has_space: bool| #[trigger] valid_inquiry_address_spec(bytes_of(trim_of(reply_to)), has_space)
    &&& short_text_ok(trim_of(body), 2_000, 8_192)
}

pub open spec fn inquiry_added(before: Data, after: Data, reply_to: Seq<char>, body: Seq<char>) -> bool {
    exists|id: u128| !before.inquiries.contains_key(id) && after == (Data {
        inquiries: #[trigger] before.inquiries.insert(id, InquiryRow { reply_to, body, reviewed: false }),
        recent_inquiries: before.recent_inquiries + 1,
        ..before
    })
}

/// 送信元ごとの上限はこの操作の外（`inquiry_sources.rs`）で判定する。
pub open spec fn send_inquiry_contract(
    before: Data,
    after: Data,
    reply_to: Seq<char>,
    body: Seq<char>,
    result: Result<bool, ApiError>,
) -> bool {
    let under_limit = 0 <= before.recent_inquiries < 60;
    let added = inquiry_added(before, after, trim_of(reply_to), trim_of(body));
    match result {
        Ok(done) => done && valid_inquiry(reply_to, body) && under_limit && added,
        Err(ApiError::InvalidInquiry) => after == before,
        Err(ApiError::InquiryLimit) => !under_limit && after == before,
        Err(ApiError::Database) => after == before || valid_inquiry(reply_to, body) && under_limit && added,
        Err(_) => false,
    }
}

pub open spec fn open_inquiry(data: Data, id: u128) -> bool {
    data.inquiries.contains_key(id) && !data.inquiries[id].reviewed
}

/// 確認済みにする。返信先と本文は維持する。
pub open spec fn inquiry_closed(data: Data, id: u128) -> Data {
    Data { inquiries: data.inquiries.insert(id, InquiryRow { reviewed: true, ..data.inquiries[id] }), ..data }
}

pub open spec fn close_inquiry_contract(
    before: Data,
    after: Data,
    actor: Seq<char>,
    id: u128,
    result: Result<bool, ApiError>,
) -> bool {
    let allowed = is_admin(before, actor) && open_inquiry(before, id);
    match result {
        Ok(true) => allowed && after == inquiry_closed(before, id),
        Ok(false) => is_admin(before, actor) && !open_inquiry(before, id) && after == before,
        Err(ApiError::Forbidden) => !is_admin(before, actor) && after == before,
        Err(ApiError::Database) => after == before || allowed && after == inquiry_closed(before, id),
        Err(_) => false,
    }
}

} // verus!
