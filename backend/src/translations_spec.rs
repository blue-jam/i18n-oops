//! 翻訳の依頼と処理の契約。何も実行しない。
//!
//! 契約の読み方は `accounts_spec.rs` と同じ。末尾は、契約から導ける性質。

#![allow(dead_code)]

use vstd::prelude::*;

#[cfg(verus_only)]
use crate::{
    api_policy_spec::supported_language_spec,
    input::trim_of,
    posts_spec::{delete_post_contract, valid_content},
    state::{
        daily_count, is_admin, is_member, is_public, member_pending_translations, translation,
        views, with_translation,
    },
};
#[allow(unused_imports)] // Some names appear only in specifications.
use crate::{
    db::ApiError,
    models::PendingTranslation,
    state::{Data, TranslationRow},
};

verus! {

pub open spec fn pending_row(requester: Seq<char>) -> TranslationRow {
    TranslationRow { status: "pending"@, body: None, alts: None, machine: None, requester: Some(requester) }
}

pub open spec fn has_status(data: Data, post: u128, language: Seq<char>, status: Seq<char>) -> bool {
    translation(data, post, language) matches Some(row) && row.status == status
}

/// 保留中か公開済みなら、依頼は枠を使わない
pub open spec fn already_requested(data: Data, post: u128, language: Seq<char>) -> bool {
    has_status(data, post, language, "pending"@) || has_status(data, post, language, "published"@)
}

pub open spec fn requested(data: Data, actor: Seq<char>, post: u128, language: Seq<char>) -> Data {
    Data {
        daily_translations: data.daily_translations.insert(actor, daily_count(data.daily_translations, actor) + 1),
        pending_translations: data.pending_translations + 1,
        ..with_translation(data, post, language, pending_row(actor))
    }
}

pub open spec fn has_room(data: Data, actor: Seq<char>) -> bool {
    &&& 0 <= daily_count(data.daily_translations, actor) < data.daily_translation_limit
    &&& 0 <= data.pending_translations < data.pending_translation_limit
    &&& member_has_room(data, actor)
}

pub open spec fn member_has_room(data: Data, actor: Seq<char>) -> bool {
    0 <= member_pending_translations(data, actor) < data.member_pending_translation_limit
}

pub open spec fn request_translation_contract(
    before: Data,
    after: Data,
    actor: Seq<char>,
    post: u128,
    language: Seq<char>,
    result: Result<bool, ApiError>,
) -> bool {
    let visible = is_public(before, post);
    let valid = supported_language_spec(language) && visible && before.posts[post].language != language;
    let fresh = !already_requested(before, post, language);
    let allowed = is_member(before, actor) && valid && fresh && has_room(before, actor);
    match result {
        Ok(true) => is_member(before, actor) && valid && (
            !fresh && after == before
            || allowed && after == requested(before, actor, post, language)),
        Ok(false) => is_member(before, actor) && !visible && after == before,
        Err(ApiError::Forbidden) => !is_member(before, actor) && after == before,
        Err(ApiError::InvalidLanguage) => visible && !valid && after == before,
        Err(ApiError::TranslationDailyLimit) | Err(ApiError::TranslationQueueFull) =>
            fresh && !has_room(before, actor) && after == before,
        Err(ApiError::TranslationMemberQueueFull) =>
            fresh && !member_has_room(before, actor) && after == before,
        Err(ApiError::Database) => after == before
            || allowed && after == requested(before, actor, post, language),
        Err(_) => false,
    }
}

pub open spec fn pending_translations_contract(
    data: Data,
    actor: Seq<char>,
    result: Result<Vec<PendingTranslation>, ApiError>,
) -> bool {
    match result {
        Ok(_) => is_admin(data, actor),
        Err(ApiError::Forbidden) => !is_admin(data, actor),
        Err(error) => error == ApiError::Database,
    }
}

/// 翻訳の入力: (本文, 代替テキスト, 機械翻訳か)。`None` は失敗の記録。
pub type Translated = Option<(String, Vec<String>, bool)>;

/// 原文の代替テキストがある画像にだけ、訳の代替テキストがある
pub open spec fn alts_match(source: Seq<Seq<char>>, translated: Seq<Seq<char>>) -> bool {
    source.len() == translated.len() && forall|i: int| 0 <= i < source.len()
        ==> (trim_of(#[trigger] source[i]).len() == 0) == (trim_of(translated[i]).len() == 0)
}

pub open spec fn valid_translation(data: Data, post: u128, language: Seq<char>, text: Translated) -> bool {
    text matches Some(text) ==> {
        &&& valid_content(text.0@, language, views(text.1@))
        &&& data.alts.contains_key(post)
        &&& alts_match(data.alts[post], views(text.1@))
    }
}

pub open spec fn finished_row(text: Translated) -> TranslationRow {
    match text {
        Some(text) => TranslationRow {
            status: "published"@,
            body: Some(trim_of(text.0@)),
            alts: Some(views(text.1@)),
            machine: Some(text.2),
            requester: None,
        },
        None => TranslationRow { status: "failed"@, body: None, alts: None, machine: None, requester: None },
    }
}

/// 保留中の1件だけを公開か失敗にする。原文とほかの翻訳は変わらない。
pub open spec fn finished(data: Data, post: u128, language: Seq<char>, text: Translated) -> Data {
    Data {
        pending_translations: data.pending_translations - 1,
        ..with_translation(data, post, language, finished_row(text))
    }
}

pub open spec fn finish_translation_contract(
    before: Data,
    after: Data,
    actor: Seq<char>,
    post: u128,
    language: Seq<char>,
    text: Translated,
    result: Result<bool, ApiError>,
) -> bool {
    let waiting = is_public(before, post) && has_status(before, post, language, "pending"@);
    let allowed = is_admin(before, actor) && waiting && valid_translation(before, post, language, text);
    match result {
        Ok(true) => allowed && after == finished(before, post, language, text),
        Ok(false) => is_admin(before, actor) && !waiting && after == before,
        Err(ApiError::Forbidden) => !is_admin(before, actor) && after == before,
        Err(ApiError::InvalidBody) | Err(ApiError::InvalidLanguage) | Err(ApiError::InvalidAlt) =>
            waiting && !valid_translation(before, post, language, text) && after == before,
        Err(ApiError::Database) => after == before
            || allowed && after == finished(before, post, language, text),
        Err(_) => false,
    }
}

// ──────────────────── 契約から導けること ────────────────────

/// 公開済みの訳文は、どの処理結果でも書き換わらない。
proof fn published_translation_is_never_overwritten(
    before: Data,
    after: Data,
    actor: Seq<char>,
    post: u128,
    language: Seq<char>,
    text: Translated,
    result: Result<bool, ApiError>,
)
    requires
        finish_translation_contract(before, after, actor, post, language, text, result),
        has_status(before, post, language, "published"@),
    ensures
        after == before,
{
    reveal_strlit("pending");
    reveal_strlit("published");
    assert("pending"@.len() != "published"@.len());
}

/// 投稿を削除したあとの処理は、何も残さない。
proof fn deleted_post_gets_no_translation(
    start: Data,
    deleted: Data,
    after: Data,
    owner: Seq<char>,
    admin: Seq<char>,
    post: u128,
    language: Seq<char>,
    text: Translated,
    result: Result<bool, ApiError>,
)
    requires
        delete_post_contract(start, deleted, owner, post, Ok(true)),
        finish_translation_contract(deleted, after, admin, post, language, text, result),
    ensures
        after == deleted,
        result != Ok::<bool, ApiError>(true),
        translation(after, post, language) is None,
{
}

} // verus!
