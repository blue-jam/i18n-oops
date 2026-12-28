//! `register`、`updateProfile`、`account`、`profile` の契約。何も実行しない。
//!
//! 契約は、呼び出し前の状態 `before`、呼び出し後の状態 `after`、入力、戻り値 `result` についての命題。
//! 成功したときの新しい状態と、拒否・失敗したときに何も変わらないことを、分岐ごとに述べる。

#![allow(dead_code)]

use vstd::prelude::*;

#[allow(unused_imports)] // Some names appear only in specifications.
use crate::{
    accounts::Account,
    api_policy::AccountStatus,
    db::ApiError,
    models::Profile,
    state::{Data, ProfileRow},
};
#[cfg(verus_only)]
use crate::{
    api_policy_spec::{
        lowercase_bytes_spec, reserved_user_id_bytes_spec, supported_language_spec,
        valid_user_id_spec,
    },
    input::{bytes_of, plain_name, short_text_ok, text_of, trim_of},
    models::{profile_name, profile_user_id},
    state::{has_role, is_admin, is_member},
};

verus! {

/// 登録で使うユーザーID（小文字）。形式不正と予約語は `None`。
pub open spec fn registered_id(user_id: Seq<char>) -> Option<Seq<char>> {
    let raw = bytes_of(trim_of(user_id));
    if valid_user_id_spec(raw) && !reserved_user_id_bytes_spec(lowercase_bytes_spec(raw)) {
        Some(text_of(lowercase_bytes_spec(raw)))
    } else {
        None
    }
}

pub open spec fn user_id_taken(data: Data, user_id: Seq<char>) -> bool {
    exists|uid: Seq<char>| #[trigger] data.profiles.contains_key(uid) && data.profiles[uid].user_id == user_id
}

/// 利用者ロールとプロフィールを同時に作った状態
pub open spec fn registered(data: Data, actor: Seq<char>, user_id: Seq<char>, name: Seq<char>) -> Data {
    Data {
        identities: data.identities.insert(actor, ("member"@, true)),
        profiles: data.profiles.insert(actor, ProfileRow { user_id, display_name: name, language: None }),
        ..data
    }
}

pub open spec fn register_contract(
    before: Data,
    after: Data,
    actor: Seq<char>,
    user_id: Seq<char>,
    display_name: Seq<char>,
    result: Result<Profile, ApiError>,
) -> bool {
    let id = registered_id(user_id);
    let name = trim_of(display_name);
    let valid_name = short_text_ok(name, 50, 512) && plain_name(name);
    let taken_uid = before.identities.contains_key(actor) || before.withdrawals.contains(actor);
    let allowed = id is Some && valid_name && !taken_uid && !user_id_taken(before, id->0);
    match result {
        Ok(_) => allowed && after == registered(before, actor, id->0, name),
        Err(ApiError::InvalidUserId) => id is None && after == before,
        Err(ApiError::InvalidDisplayName) => !valid_name && after == before,
        Err(ApiError::Forbidden) => taken_uid && after == before,
        Err(ApiError::UserIdTaken) => user_id_taken(before, id->0) && after == before,
        Err(ApiError::Database) => after == before || allowed && after == registered(before, actor, id->0, name),
        Err(_) => false,
    }
}

/// 表示名と既定の投稿言語だけを変え、ユーザーIDは維持した状態
pub open spec fn profile_updated(data: Data, actor: Seq<char>, name: Seq<char>, language: Option<Seq<char>>) -> Data {
    Data {
        profiles: data.profiles.insert(
            actor,
            ProfileRow { display_name: name, language, ..data.profiles[actor] },
        ),
        ..data
    }
}

pub open spec fn optional_view(value: Option<&str>) -> Option<Seq<char>> {
    match value {
        Some(value) => Some(value@),
        None => None,
    }
}

pub open spec fn update_profile_contract(
    before: Data,
    after: Data,
    actor: Seq<char>,
    display_name: Seq<char>,
    language: Option<Seq<char>>,
    result: Result<Profile, ApiError>,
) -> bool {
    let name = trim_of(display_name);
    let valid_name = short_text_ok(name, 50, 512) && plain_name(name);
    let valid_language = language matches Some(value) ==> supported_language_spec(value);
    let allowed = valid_name && valid_language && is_member(before, actor) && before.profiles.contains_key(actor);
    match result {
        Ok(_) => allowed && after == profile_updated(before, actor, name, language),
        Err(ApiError::InvalidDisplayName) => !valid_name && after == before,
        Err(ApiError::InvalidLanguage) => !valid_language && after == before,
        Err(ApiError::Forbidden) => !is_member(before, actor) && after == before,
        Err(ApiError::Database) => after == before || allowed && after == profile_updated(before, actor, name, language),
        Err(_) => false,
    }
}

/// 保存内容から決まるアカウントの状態
pub open spec fn status_of(data: Data, uid: Seq<char>) -> AccountStatus {
    if is_member(data, uid) {
        AccountStatus::Member
    } else if is_admin(data, uid) {
        AccountStatus::Admin
    } else if data.identities.contains_key(uid) {
        AccountStatus::Restricted
    } else if data.withdrawals.contains(uid) {
        AccountStatus::Withdrawn
    } else {
        AccountStatus::Unregistered
    }
}

/// 未ログインは `None`。プロフィールと既定の言語は、有効な利用者本人の分だけを返す。
pub open spec fn account_contract(
    data: Data,
    actor: Option<Seq<char>>,
    result: Result<Option<Account>, ApiError>,
) -> bool {
    match result {
        Ok(None) => actor is None,
        Ok(Some(account)) => actor matches Some(uid) && {
            &&& account.status == status_of(data, uid)
            &&& account.profile is Some <==> is_member(data, uid)
            &&& account.profile matches Some(profile) ==> data.profiles.contains_key(uid)
                && profile_user_id(&profile) == data.profiles[uid].user_id
                && profile_name(&profile) == data.profiles[uid].display_name
            &&& !is_member(data, uid) ==> account.default_language is None
        },
        Err(error) => error == ApiError::Database,
    }
}

/// 形式が正しいIDだけを、小文字にして探す。
pub open spec fn profile_contract(
    data: Data,
    user_id: Seq<char>,
    result: Result<Option<Profile>, ApiError>,
) -> bool {
    let raw = bytes_of(user_id);
    match result {
        Ok(Some(profile)) => valid_user_id_spec(raw)
            && profile_user_id(&profile) == text_of(lowercase_bytes_spec(raw))
            && user_id_taken(data, profile_user_id(&profile)),
        Ok(None) => valid_user_id_spec(raw) ==> !user_id_taken(data, text_of(lowercase_bytes_spec(raw))),
        Err(error) => error == ApiError::Database,
    }
}

} // verus!
