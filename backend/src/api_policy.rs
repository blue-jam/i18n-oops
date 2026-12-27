//! Executable API domain decisions and state transitions. Database calls and wire types live outside this module.

use ::vstd::prelude::*;

#[cfg(verus_only)]
use crate::api_policy_spec::{
    account_status_spec, all_tags_persisted_spec, ascii_lower_byte, ascii_space_or_control,
    can_accept_from_source_spec, can_accept_inquiry_spec, can_add_basic_tag_spec,
    can_complete_review_spec, can_moderate_visible_post_spec, can_register_spec,
    can_submit_tag_request_spec, certificate_cache_ttl_spec, composite_on_white_spec,
    decide_tag_save_spec, firebase_claims_allowed_spec, has_byte_in_range, has_enabled_role_spec,
    image_dimensions_allowed_spec, image_fields_complete_spec, image_needs_downscale_spec,
    image_variant_spec, in_prefix_u128, listed_post_visible_spec, lowercase_bytes_spec,
    next_daily_count_spec, next_upload_field_spec, no_ascii_space_or_control,
    owner_can_change_post_spec, page_size_spec, pending_review_spec, post_content_check_spec,
    public_post_visible_spec, recent_authentication_spec, required_role_spec,
    reserved_user_id_bytes_spec, reserved_user_id_spec, same_tag_set_u128, strictly_sorted_u128,
    supported_language_spec, tag_selection_allowed_spec, text_within_limits_spec,
    unique_at_with_dotted_domain, upload_chunk_fits_spec, user_id_byte_allowed,
    valid_cursor_split_spec, valid_inquiry_address_spec, valid_post_content_spec,
    valid_user_id_spec, withdrawal_action_spec,
};

verus! {

pub const MAX_POST_BODY_BYTES: usize = 16_384;
pub const MAX_POST_BODY_GRAPHEMES: usize = 1_000;
pub const MAX_ALT_BYTES: usize = 4_096;
pub const MAX_ALT_GRAPHEMES: usize = 500;
pub const MAX_TAG_FIELD_BYTES: usize = 36;
pub const MAX_TAGS_PER_POST: usize = 10;
pub const MAX_IMAGES_PER_POST: usize = 4;
pub const MAX_IMAGE_FILE_BYTES: usize = 10_000_000;
pub const MAX_UPLOAD_REQUEST_BYTES: usize = 40_128_000;
pub const MAX_IMAGE_DIMENSION: u32 = 12_000;
pub const MAX_IMAGE_PIXELS: u32 = 24_000_000;
pub const MAX_STORED_IMAGE_EDGE: u32 = 4_096;
pub const MAX_CERT_CACHE_TTL_SECS: u64 = 86_400;
pub const RECENT_AUTH_WINDOW_SECS: u64 = 300;
pub const PAGE_LIMIT: usize = 12;
pub const MAX_BASIC_TAGS: i64 = 100;
pub const MAX_OPEN_TAG_REQUESTS: i64 = 5;
pub const MAX_HOURLY_INQUIRIES: i64 = 60;
pub const MAX_HOURLY_INQUIRIES_PER_SOURCE: usize = 5;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AccountStatus {
    Unregistered,
    Member,
    Admin,
    Restricted,
    Withdrawn,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Withdrawal {
    DeleteLocalData,
    RetryFirebase,
    AlreadyFinished,
    Reject,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RestrictedOperation {
    PublishPost,
    DeletePost,
    SetPostTags,
    UpdateProfile,
    ReportPost,
    ListReports,
    ListInquiries,
    HidePost,
    DismissReport,
    SaveTag,
    CloseInquiry,
    React,
    RequestTag,
    ReviewTags,
    RequestTranslation,
    ReviewTranslations,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UploadField {
    Body,
    Language,
    Alt,
    Tag,
    Image,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TextMetrics {
    pub bytes: usize,
    pub graphemes: usize,
    pub contains_nul: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PostContentCheck {
    Valid,
    InvalidBody,
    InvalidLanguage,
    InvalidAlt,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TagSaveDecision {
    Update,
    Insert,
    InvalidTag,
    TagLimit,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TranslationState {
    Missing,
    Pending,
    Failed,
    Published,
}

pub fn translation_state(status: Option<&str>) -> (state: TranslationState)
    ensures
        (state == TranslationState::Pending) == (status is Some && status->Some_0@ == "pending"@),
        (state == TranslationState::Published) == (status is Some && status->Some_0@ == "published"@),
{
    let Some(value) = status else {
        return TranslationState::Missing;
    };
    if value == "pending" {
        TranslationState::Pending
    } else if value == "published" {
        TranslationState::Published
    } else if value == "failed" {
        TranslationState::Failed
    } else {
        TranslationState::Missing
    }
}

/// A retry consumes quota only when it moves a missing or failed translation into the queue.
pub fn translation_needs_intake(state: TranslationState) -> (needed: bool)
    ensures needed == (state == TranslationState::Missing || state == TranslationState::Failed),
{
    matches!(state, TranslationState::Missing | TranslationState::Failed)
}

pub fn translation_can_finish(visible: bool, state: TranslationState) -> (allowed: bool)
    ensures allowed == (visible && state == TranslationState::Pending),
{
    visible && matches!(state, TranslationState::Pending)
}

pub fn translation_queue_has_room(pending: i64, limit: i64) -> (allowed: bool)
    ensures allowed == (0 <= pending < limit),
{
    pending >= 0 && pending < limit
}

/// Model one language on a post under the shared post lock. Deletion removes the
/// row and its translation in both serialization orders.
proof fn translation_delete_and_finish(
    before: Option<TranslationState>,
    finish: TranslationState,
)
    requires finish == TranslationState::Published || finish == TranslationState::Failed
    ensures
        translation_delete_model(translation_finish_model(before, finish))
            == translation_finish_model(translation_delete_model(before), finish),
        translation_delete_model(translation_finish_model(before, finish)).is_none(),
        translation_finish_model(Some(TranslationState::Published), finish)
            == Some(TranslationState::Published),
{
}

spec fn translation_finish_model(before: Option<TranslationState>, finish: TranslationState) -> Option<TranslationState> {
    match before {
        Some(TranslationState::Pending) => Some(finish),
        _ => before,
    }
}

spec fn translation_delete_model(_before: Option<TranslationState>) -> Option<TranslationState> {
    None
}

/// 操作に必要なロールを返す
///
/// 利用者の操作には `member`、通報・問い合わせ・モデレーションの操作には `admin` を要求する。
pub fn required_role(operation: RestrictedOperation) -> (role: &'static str)
    ensures
        required_role_spec(operation, role@),
{
    match operation {
        RestrictedOperation::PublishPost
        | RestrictedOperation::DeletePost
        | RestrictedOperation::SetPostTags
        | RestrictedOperation::UpdateProfile
        | RestrictedOperation::React
        | RestrictedOperation::RequestTag
        | RestrictedOperation::RequestTranslation
        | RestrictedOperation::ReportPost => "member",
        RestrictedOperation::ListReports
        | RestrictedOperation::ListInquiries
        | RestrictedOperation::HidePost
        | RestrictedOperation::DismissReport
        | RestrictedOperation::SaveTag
        | RestrictedOperation::ReviewTags
        | RestrictedOperation::ReviewTranslations
        | RestrictedOperation::CloseInquiry => "admin",
    }
}

/// 有効なロールが要求されたロールと一致するか判定する
pub fn has_enabled_role(actual: &str, enabled: bool, required: &str) -> (allowed: bool)
    ensures
        has_enabled_role_spec(actual@, enabled, required@, allowed),
{
    enabled && actual == required
}

/// An existing identity takes priority over the withdrawal marker.
pub fn account_status(kind: Option<&str>, enabled: bool, withdrawn: bool) -> (status: AccountStatus)
    ensures
        status == account_status_spec(kind, enabled, withdrawn),
{
    match kind {
        Some(role) if has_enabled_role(role, enabled, "member") => AccountStatus::Member,
        Some(role) if has_enabled_role(role, enabled, "admin") => AccountStatus::Admin,
        Some(_) => AccountStatus::Restricted,
        None if withdrawn => AccountStatus::Withdrawn,
        None => AccountStatus::Unregistered,
    }
}

/// 新規利用者登録が可能か判定する
///
/// 既存のロールも退会記録もない UID にだけ許可する。
pub fn can_register(has_identity: bool, has_withdrawal: bool) -> (allowed: bool)
    ensures
        can_register_spec(has_identity, has_withdrawal, allowed),
{
    !has_identity && !has_withdrawal
}

/// 投稿のタグ変更・削除の許可を判定する
///
/// 所有者本人の操作に限定し、非表示の投稿は削除（`allow_hidden = true`）のときだけ許可する。
pub fn owner_can_change_post(actor: &str, owner: &str, hidden: bool, allow_hidden: bool) -> (allowed: bool)
    ensures
        owner_can_change_post_spec(actor@, owner@, hidden, allow_hidden, allowed),
{
    actor == owner && (allow_hidden || !hidden)
}

/// Allows only the two publicly supported language codes.
pub fn supported_language(language: &str) -> (supported: bool)
    ensures
        supported == supported_language_spec(language@),
{
    language == "ja" || language == "en"
}

/// The ID has 3 to 20 ASCII bytes, with letters or digits at both ends.
pub fn valid_user_id(bytes: &[u8]) -> (valid: bool)
    ensures
        valid == valid_user_id_spec(bytes@),
{
    if !(3..=20).contains(&bytes.len()) {
        return false;
    }
    let mut index = 0;
    while index < bytes.len()
        invariant
            3 <= bytes@.len() && bytes@.len() <= 20 && index <= bytes@.len(),
            forall|i: int|
                0 <= i < index ==> user_id_byte_allowed(
                    #[trigger] bytes@[i],
                    i == 0 || i == bytes@.len() - 1,
                ),
        decreases bytes@.len() - index,
    {
        let byte = bytes[index];
        let alphanumeric = (byte as char).is_ascii_alphanumeric();
        let separator = index != 0 && index != bytes.len() - 1 && (byte == b'-' || byte == b'_');
        if !alphanumeric && !separator {
            return false;
        }
        index += 1;
    }
    true
}

fn bytes_eq(left: &[u8], right: &[u8]) -> (same: bool)
    ensures
        same == (left@ == right@),
{
    if left.len() != right.len() {
        return false;
    }
    let mut index: usize = 0;
    while index < left.len()
        invariant
            left@.len() == right@.len(),
            index <= left@.len(),
            forall|i: int| 0 <= i < index ==> left@[i] == right@[i],
        decreases left@.len() - index,
    {
        if left[index] != right[index] {
            return false;
        }
        index += 1;
    }
    proof {
        assert(left@ =~= right@);
    }
    true
}

pub fn reserved_user_id(value: &str) -> (reserved: bool)
    ensures
        reserved == reserved_user_id_spec(value@),
{
    value == "admin"
        || value == "administrator"
        || value == "support"
        || value == "operator"
        || value == "system"
        || value == "i18n-oops"
        || value == "i18n_oops"
}

pub fn reserved_user_id_bytes(bytes: &[u8]) -> (reserved: bool)
    ensures
        reserved == reserved_user_id_bytes_spec(bytes@),
{
    let admin: [u8; 5] = [b'a', b'd', b'm', b'i', b'n'];
    let administrator: [u8; 13] = [
        b'a', b'd', b'm', b'i', b'n', b'i', b's', b't', b'r', b'a', b't', b'o', b'r',
    ];
    let support: [u8; 7] = [b's', b'u', b'p', b'p', b'o', b'r', b't'];
    let operator: [u8; 8] = [b'o', b'p', b'e', b'r', b'a', b't', b'o', b'r'];
    let system: [u8; 6] = [b's', b'y', b's', b't', b'e', b'm'];
    let i18n_hyphen: [u8; 9] = [b'i', b'1', b'8', b'n', b'-', b'o', b'o', b'p', b's'];
    let i18n_underscore: [u8; 9] = [b'i', b'1', b'8', b'n', b'_', b'o', b'o', b'p', b's'];
    proof {
        assert(admin@ =~= seq![b'a', b'd', b'm', b'i', b'n']);
        assert(administrator@ =~= seq![
            b'a', b'd', b'm', b'i', b'n', b'i', b's', b't', b'r', b'a', b't', b'o', b'r'
        ]);
        assert(support@ =~= seq![b's', b'u', b'p', b'p', b'o', b'r', b't']);
        assert(operator@ =~= seq![b'o', b'p', b'e', b'r', b'a', b't', b'o', b'r']);
        assert(system@ =~= seq![b's', b'y', b's', b't', b'e', b'm']);
        assert(i18n_hyphen@ =~= seq![b'i', b'1', b'8', b'n', b'-', b'o', b'o', b'p', b's']);
        assert(i18n_underscore@ =~= seq![b'i', b'1', b'8', b'n', b'_', b'o', b'o', b'p', b's']);
    }
    bytes_eq(bytes, &admin)
        || bytes_eq(bytes, &administrator)
        || bytes_eq(bytes, &support)
        || bytes_eq(bytes, &operator)
        || bytes_eq(bytes, &system)
        || bytes_eq(bytes, &i18n_hyphen)
        || bytes_eq(bytes, &i18n_underscore)
}

/// Validates and lowercases an ASCII user ID for case-insensitive lookups.
#[allow(clippy::manual_range_contains)]
pub fn normalize_user_id(bytes: &[u8]) -> (normalized: Option<Vec<u8>>)
    ensures
        normalized is Some <==> valid_user_id_spec(bytes@),
        match normalized {
            Some(out) => {
                &&& out@ == lowercase_bytes_spec(bytes@)
                &&& valid_user_id_spec(out@)
                &&& forall|i: int| 0 <= i < out@.len() ==> !(b'A' <= #[trigger] out@[i] && out@[i] <= b'Z')
            },
            None => true,
        },
{
    if !valid_user_id(bytes) {
        return None;
    }
    let mut out: Vec<u8> = Vec::new();
    let mut index: usize = 0;
    while index < bytes.len()
        invariant
            valid_user_id_spec(bytes@),
            index <= bytes@.len(),
            out@.len() == index,
            forall|i: int| 0 <= i < index ==> #[trigger] out@[i] == ascii_lower_byte(bytes@[i]),
            forall|i: int| 0 <= i < index ==> !(b'A' <= #[trigger] out@[i] && out@[i] <= b'Z'),
            forall|i: int|
                0 <= i < index ==> user_id_byte_allowed(
                    #[trigger] out@[i],
                    i == 0 || i == bytes@.len() - 1,
                ),
        decreases bytes@.len() - index,
    {
        let byte = bytes[index];
        let lower = if byte >= b'A' && byte <= b'Z' { byte + 32 } else { byte };
        proof {
            assert(user_id_byte_allowed(bytes@[index as int], index == 0 || index == bytes@.len() - 1));
        }
        out.push(lower);
        index += 1;
    }
    proof {
        assert(out@ =~= lowercase_bytes_spec(bytes@));
    }
    Some(out)
}

/// Validates, lowercases, and rejects reserved identifiers before creating a new profile.
#[allow(clippy::question_mark)]
pub fn registration_user_id(bytes: &[u8]) -> (normalized: Option<Vec<u8>>)
    ensures
        normalized is Some <==> (valid_user_id_spec(bytes@)
            && !reserved_user_id_bytes_spec(lowercase_bytes_spec(bytes@))),
        match normalized {
            Some(out) => {
                &&& out@ == lowercase_bytes_spec(bytes@)
                &&& valid_user_id_spec(out@)
                &&& !reserved_user_id_bytes_spec(out@)
                &&& forall|i: int| 0 <= i < out@.len() ==> !(b'A' <= #[trigger] out@[i] && out@[i] <= b'Z')
            },
            None => true,
        },
{
    let Some(lower) = normalize_user_id(bytes) else {
        return None;
    };
    if reserved_user_id_bytes(&lower) {
        None
    } else {
        Some(lower)
    }
}

/// Byte count and grapheme count are distinct limits.
pub fn text_within_limits(
    bytes: usize,
    graphemes: usize,
    contains_nul: bool,
    may_be_empty: bool,
    max_bytes: usize,
    max_graphemes: usize,
) -> (valid: bool)
    ensures
        valid == ((may_be_empty || bytes > 0)
            && bytes <= max_bytes
            && graphemes <= max_graphemes
            && !contains_nul),
{
    (may_be_empty || bytes != 0) && bytes <= max_bytes && graphemes <= max_graphemes && !contains_nul
}

/// Validates post body, source language, and every image alt-text entry.
pub fn validate_post_content(
    body_trimmed_empty: bool,
    body: TextMetrics,
    language: &str,
    alts: &[TextMetrics],
) -> (check: PostContentCheck)
    ensures
        (check == PostContentCheck::Valid) == valid_post_content_spec(body_trimmed_empty, body, language@, alts@),
        check == post_content_check_spec(body_trimmed_empty, body, language@, alts@),
{
    if body_trimmed_empty
        || body.bytes == 0
        || body.bytes > MAX_POST_BODY_BYTES
        || body.graphemes > MAX_POST_BODY_GRAPHEMES
    {
        return PostContentCheck::InvalidBody;
    }
    if !supported_language(language) {
        return PostContentCheck::InvalidLanguage;
    }
    if body.contains_nul {
        return PostContentCheck::InvalidBody;
    }
    let mut index: usize = 0;
    while index < alts.len()
        invariant
            !body_trimmed_empty,
            text_within_limits_spec(body, false, 16_384, 1_000),
            supported_language_spec(language@),
            index <= alts@.len(),
            forall|i: int|
                0 <= i < index ==> text_within_limits_spec(#[trigger] alts@[i], true, 4_096, 500),
        decreases alts@.len() - index,
    {
        let alt = alts[index];
        if !text_within_limits(
            alt.bytes,
            alt.graphemes,
            alt.contains_nul,
            true,
            MAX_ALT_BYTES,
            MAX_ALT_GRAPHEMES,
        ) {
            proof {
                assert(!text_within_limits_spec(alts@[index as int], true, 4_096, 500));
            }
            return PostContentCheck::InvalidAlt;
        }
        index += 1;
    }
    PostContentCheck::Valid
}

/// The mail address check is structural. It makes no claim about delivery.
pub fn inquiry_address_allowed(
    bytes: usize,
    has_local: bool,
    dotted_domain: bool,
    has_extra_at: bool,
    has_space_or_control: bool,
) -> (allowed: bool)
    ensures
        allowed == (bytes <= 254 && has_local && dotted_domain && !has_extra_at && !has_space_or_control),
{
    bytes <= 254 && has_local && dotted_domain && !has_extra_at && !has_space_or_control
}

/// Byte-level structural check for inquiry reply-to addresses: <= 254 bytes, no space or control
/// characters, exactly one `@` with a non-empty local part, and at least one `.` in the domain.
pub fn valid_inquiry_address(bytes: &[u8], has_unicode_space_or_control: bool) -> (allowed: bool)
    ensures
        allowed == valid_inquiry_address_spec(bytes@, has_unicode_space_or_control),
{
    if bytes.len() > 254 || has_unicode_space_or_control {
        return false;
    }
    let mut index: usize = 0;
    let mut at_pos: Option<usize> = None;
    let mut has_extra_at = false;
    let mut has_dot_after_at = false;

    while index < bytes.len()
        invariant
            bytes@.len() <= 254,
            !has_unicode_space_or_control,
            index <= bytes@.len(),
            forall|i: int| 0 <= i < index ==> !ascii_space_or_control(#[trigger] bytes@[i]),
            match at_pos {
                None => {
                    &&& !has_extra_at
                    &&& !has_dot_after_at
                    &&& !has_byte_in_range(bytes@, 0, index as int, b'@')
                },
                Some(pos) => {
                    &&& (pos as int) < index
                    &&& bytes@[pos as int] == b'@'
                    &&& !has_byte_in_range(bytes@, 0, pos as int, b'@')
                    &&& (has_extra_at <==> has_byte_in_range(bytes@, pos as int + 1, index as int, b'@'))
                    &&& (has_dot_after_at <==> has_byte_in_range(bytes@, pos as int + 1, index as int, b'.'))
                },
            },
        decreases bytes@.len() - index,
    {
        let byte = bytes[index];
        if byte <= b' ' || byte == 0x7f {
            proof {
                assert(ascii_space_or_control(bytes@[index as int]));
            }
            return false;
        }
        match at_pos {
            None => {
                if byte == b'@' {
                    at_pos = Some(index);
                }
            }
            Some(_pos) => {
                if byte == b'@' {
                    proof {
                        assert(bytes@[index as int] == b'@');
                        assert(_pos as int + 1 <= index as int);
                    }
                    has_extra_at = true;
                } else if byte == b'.' {
                    proof {
                        assert(bytes@[index as int] == b'.');
                        assert(_pos as int + 1 <= index as int);
                    }
                    has_dot_after_at = true;
                }
            }
        }
        index += 1;
    }

    match at_pos {
        Some(pos) => {
            let allowed = inquiry_address_allowed(bytes.len(), pos > 0, has_dot_after_at, has_extra_at, false);
            proof {
                if allowed {
                    assert(unique_at_with_dotted_domain(bytes@, pos as int));
                } else {
                    assert forall|other: int| !#[trigger] unique_at_with_dotted_domain(bytes@, other) by {
                        if other == pos as int {
                            // Fails one of: 1 <= pos, !has_extra_at, has_dot_after_at.
                        } else if 1 <= other && other < bytes@.len() && bytes@[other] == b'@' {
                            if other < pos as int {
                                assert(has_byte_in_range(bytes@, 0, pos as int, b'@'));
                            } else {
                                assert(bytes@[pos as int] == b'@');
                                assert(has_byte_in_range(bytes@, 0, other, b'@'));
                            }
                        }
                    };
                }
            }
            allowed
        }
        None => {
            proof {
                assert forall|other: int| !#[trigger] unique_at_with_dotted_domain(bytes@, other) by {
                    if 1 <= other && other < bytes@.len() && bytes@[other] == b'@' {
                        assert(has_byte_in_range(bytes@, 0, bytes@.len() as int, b'@'));
                    }
                };
            }
            false
        }
    }
}

/// 再認証から5分（300秒）以内か判定する
///
/// 未来の認証時刻は拒否する。
pub fn recent_authentication(now: u64, authenticated_at: u64) -> (recent: bool)
    ensures
        recent_authentication_spec(now, authenticated_at, recent),
{
    authenticated_at <= now && now - authenticated_at <= RECENT_AUTH_WINDOW_SECS
}

/// Validates decoded Firebase ID token claims beyond signature and audience checks.
#[allow(clippy::too_many_arguments)]
pub fn firebase_claims_allowed(
    sub_bytes: usize,
    sub_chars: usize,
    sub_has_nul: bool,
    now: u64,
    iat: u64,
    auth_time: u64,
    provider: &str,
    has_tenant: bool,
) -> (allowed: bool)
    ensures
        allowed == firebase_claims_allowed_spec(
            sub_bytes,
            sub_chars,
            sub_has_nul,
            now,
            iat,
            auth_time,
            provider@,
            has_tenant,
        ),
        allowed ==> auth_time <= now,
{
    sub_bytes > 0
        && sub_chars <= 128
        && !sub_has_nul
        && iat <= now
        && auth_time <= iat
        && provider == "google.com"
        && !has_tenant
}

/// Caps Google certificate cache lifetime at 24 hours without underflowing when age >= max_age.
pub fn certificate_cache_ttl(max_age: u64, age: u64) -> (ttl: u64)
    ensures
        ttl as int == certificate_cache_ttl_spec(max_age, age),
        ttl <= MAX_CERT_CACHE_TTL_SECS,
{
    if age >= max_age {
        0
    } else {
        let remaining = max_age - age;
        if remaining > MAX_CERT_CACHE_TTL_SECS {
            MAX_CERT_CACHE_TTL_SECS
        } else {
            remaining
        }
    }
}

/// A completed withdrawal is idempotent. A pending one retries only Firebase.
pub fn withdrawal_action(kind: Option<&str>, firebase_deleted: Option<bool>) -> (action: Withdrawal)
    ensures
        action == withdrawal_action_spec(kind, firebase_deleted),
{
    if let Some(role) = kind {
        return if role == "member" {
            Withdrawal::DeleteLocalData
        } else {
            Withdrawal::Reject
        };
    }
    match firebase_deleted {
        Some(true) => Withdrawal::AlreadyFinished,
        Some(false) => Withdrawal::RetryFirebase,
        None => Withdrawal::Reject,
    }
}

/// 日次投稿上限の次のカウント値を計算する
///
/// 現在値が非負かつ上限未満なら1増やした値を返す。それ以外は `None`。
pub fn next_daily_count(current: i32, limit: i32) -> (next: Option<i32>)
    ensures
        next_daily_count_spec(current, limit, next),
{
    if current >= 0 && current < limit {
        Some(current + 1)
    } else {
        None
    }
}

/// Checks strict descending order by creation time, then by post ID.
pub fn timeline_key_precedes(newer: (i128, u128), older: (i128, u128)) -> (precedes: bool)
    ensures
        precedes <==> (newer.0 > older.0 || (newer.0 == older.0 && newer.1 > older.1)),
{
    newer.0 > older.0 || (newer.0 == older.0 && newer.1 > older.1)
}

/// 1ページあたりの表示件数と次ページの有無を返す
pub fn page_size(fetched: usize) -> (page: (usize, bool))
    ensures
        page_size_spec(fetched, page),
{
    if fetched > PAGE_LIMIT {
        (PAGE_LIMIT, true)
    } else {
        (fetched, false)
    }
}

/// Locates the first `|` delimiter in a pagination cursor, requiring non-empty date and ID halves.
pub fn cursor_split_index(bytes: &[u8]) -> (split: Option<usize>)
    ensures
        match split {
            Some(idx) => valid_cursor_split_spec(bytes@, idx),
            None => forall|idx: usize| !#[trigger] valid_cursor_split_spec(bytes@, idx),
        },
{
    let mut index: usize = 0;
    while index < bytes.len()
        invariant
            index <= bytes@.len(),
            !has_byte_in_range(bytes@, 0, index as int, b'|'),
        decreases bytes@.len() - index,
    {
        if bytes[index] == b'|' {
            if index == 0 || index + 1 >= bytes.len() {
                proof {
                    assert forall|other: usize| !#[trigger] valid_cursor_split_spec(bytes@, other) by {
                        if other == index {
                            // Fails non-empty prefix/suffix bounds.
                        } else if 1 <= other && (other as int) + 1 < bytes@.len() && bytes@[other as int] == b'|' {
                            if (other as int) < (index as int) {
                                assert(has_byte_in_range(bytes@, 0, index as int, b'|'));
                            } else {
                                assert(bytes@[index as int] == b'|');
                                assert(has_byte_in_range(bytes@, 0, other as int, b'|'));
                            }
                        }
                    };
                }
                return None;
            }
            return Some(index);
        }
        index += 1;
    }
    proof {
        assert forall|other: usize| !#[trigger] valid_cursor_split_spec(bytes@, other) by {
            if 1 <= other && (other as int) + 1 < bytes@.len() && bytes@[other as int] == b'|' {
                assert(has_byte_in_range(bytes@, 0, bytes@.len() as int, b'|'));
            }
        };
    }
    None
}

/// 投稿に付与できるタグ数の上限（10件）を超えていないか判定する
pub fn tag_selection_allowed(requested: usize) -> (allowed: bool)
    ensures
        tag_selection_allowed_spec(requested, allowed),
{
    requested <= MAX_TAGS_PER_POST
}

/// Validates <= 10 requested tag IDs and produces a strictly sorted, duplicate-free list preserving
/// the exact set of requested tag IDs.
pub fn normalize_tag_ids(tags: &[u128]) -> (normalized: Option<Vec<u128>>)
    ensures
        normalized is Some <==> tags@.len() <= MAX_TAGS_PER_POST,
        match normalized {
            Some(out) => {
                &&& out@.len() <= tags@.len()
                &&& out@.len() <= MAX_TAGS_PER_POST
                &&& strictly_sorted_u128(out@)
                &&& same_tag_set_u128(tags@, out@)
            },
            None => true,
        },
{
    if !tag_selection_allowed(tags.len()) {
        return None;
    }
    let mut out: Vec<u128> = Vec::new();
    let mut idx: usize = 0;

    while idx < tags.len()
        invariant
            tags@.len() <= MAX_TAGS_PER_POST,
            idx <= tags@.len(),
            out@.len() <= idx,
            strictly_sorted_u128(out@),
            forall|k: int| 0 <= k < idx ==> out@.contains(#[trigger] tags@[k]),
            forall|k: int| 0 <= k < out@.len() ==> in_prefix_u128(tags@, idx as int, #[trigger] out@[k]),
        decreases tags@.len() - idx,
    {
        let candidate = tags[idx];
        let mut pos: usize = 0;
            while pos < out.len() && out[pos] < candidate
                invariant
                    pos <= out@.len(),
                    strictly_sorted_u128(out@),
                    forall|k: int| 0 <= k < pos ==> #[trigger] out@[k] < candidate,
                decreases out@.len() - pos,
            {
                pos += 1;
            }

            if pos < out.len() && out[pos] == candidate {
                proof {
                    assert(out@[pos as int] == candidate);
                    assert(out@.contains(candidate));
                }
            } else {
                let ghost prev = out@;
                let mut next: Vec<u128> = Vec::new();
                let mut left: usize = 0;
                while left < pos
                    invariant
                        out@ == prev,
                        pos <= prev.len(),
                        left <= pos,
                        next@.len() == left,
                        forall|k: int| 0 <= k < left ==> #[trigger] next@[k] == prev[k],
                    decreases pos - left,
                {
                    next.push(out[left]);
                    left += 1;
                }
                next.push(candidate);
                let mut right: usize = pos;
                while right < out.len()
                    invariant
                        pos <= right && right <= prev.len(),
                        out@ == prev,
                        next@.len() == right + 1,
                        forall|k: int| 0 <= k < pos ==> #[trigger] next@[k] == prev[k],
                        next@[pos as int] == candidate,
                        forall|k: int| pos < k && k <= right ==> #[trigger] next@[k] == prev[k - 1],
                    decreases prev.len() - right,
                {
                    next.push(out[right]);
                    right += 1;
                }
            proof {
                if pos < prev.len() {
                    assert(prev[pos as int] > candidate);
                }
                assert forall|a: int, b: int| 0 <= a < b < next@.len() implies next@[a] < next@[b] by {
                    if b < pos as int {
                        assert(next@[a] == prev[a]);
                        assert(next@[b] == prev[b]);
                    } else if b == pos as int {
                        assert(next@[a] == prev[a]);
                    } else if a < pos as int {
                        assert(next@[a] == prev[a]);
                        assert(next@[b] == prev[b - 1]);
                        if b - 1 > pos as int {
                            assert(prev[pos as int] < prev[b - 1]);
                        }
                    } else if a == pos as int {
                        assert(next@[b] == prev[b - 1]);
                        if b - 1 > pos as int {
                            assert(prev[pos as int] < prev[b - 1]);
                        }
                    } else {
                        assert(next@[a] == prev[a - 1]);
                        assert(next@[b] == prev[b - 1]);
                    }
                };
                assert forall|k: int| 0 <= k < idx + 1 implies next@.contains(#[trigger] tags@[k]) by {
                    if k == idx as int {
                        assert(next@[pos as int] == candidate);
                    } else {
                        assert(prev.contains(tags@[k]));
                        let w = choose|w: int| 0 <= w < prev.len() && prev[w] == tags@[k];
                        if w < pos as int {
                            assert(next@[w] == tags@[k]);
                        } else {
                            assert(next@[w + 1] == tags@[k]);
                        }
                    }
                };
                assert forall|k: int| 0 <= k < next@.len() implies in_prefix_u128(tags@, idx as int + 1, #[trigger] next@[k]) by {
                    if k == pos as int {
                        assert(tags@[idx as int] == next@[k]);
                    } else if k < pos as int {
                        assert(next@[k] == prev[k]);
                        assert(in_prefix_u128(tags@, idx as int, prev[k]));
                        let m = choose|m: int| 0 <= m < idx && #[trigger] tags@[m] == prev[k];
                        assert(tags@[m] == next@[k]);
                    } else {
                        assert(next@[k] == prev[k - 1]);
                        assert(in_prefix_u128(tags@, idx as int, prev[k - 1]));
                        let m = choose|m: int| 0 <= m < idx && #[trigger] tags@[m] == prev[k - 1];
                        assert(tags@[m] == next@[k]);
                    }
                };
            }
            out = next;
        }
        idx += 1;
    }

    proof {
        assert forall|k: int| 0 <= k < out@.len() implies tags@.contains(#[trigger] out@[k]) by {
            assert(in_prefix_u128(tags@, tags@.len() as int, out@[k]));
            let m = choose|m: int| 0 <= m < tags@.len() && #[trigger] tags@[m] == out@[k];
            assert(tags@[m] == out@[k]);
        };
    }
    Some(out)
}

/// 重複除去後のタグIDがすべてDBの既存タグとして保存されたか確認する
pub fn all_tags_persisted(normalized_len: usize, persisted_rows: u64) -> (all_known: bool)
    ensures
        all_tags_persisted_spec(normalized_len, persisted_rows, all_known),
{
    persisted_rows as u128 == normalized_len as u128
}

/// 基本タグを新規追加できるか判定する（最大100件）
pub fn can_add_basic_tag(count: i64) -> (allowed: bool)
    ensures
        can_add_basic_tag_spec(count, allowed),
{
    (0..MAX_BASIC_TAGS).contains(&count)
}

/// Validates Japanese and English tag names and enforces the 100-tag ceiling only on creation.
pub fn decide_tag_save(
    is_existing_tag: bool,
    catalog_count: Option<i64>,
    ja: TextMetrics,
    en: TextMetrics,
) -> (decision: TagSaveDecision)
    ensures
        decision == decide_tag_save_spec(is_existing_tag, catalog_count, ja, en),
{
    if !text_within_limits(ja.bytes, ja.graphemes, ja.contains_nul, false, 256, 50)
        || !text_within_limits(en.bytes, en.graphemes, en.contains_nul, false, 256, 50)
    {
        return TagSaveDecision::InvalidTag;
    }
    if is_existing_tag {
        return TagSaveDecision::Update;
    }
    match catalog_count {
        Some(count) if can_add_basic_tag(count) => TagSaveDecision::Insert,
        _ => TagSaveDecision::TagLimit,
    }
}

/// 利用者がタグを申請できるか判定する（未処理の申請は5件まで）
pub fn can_submit_tag_request(open: i64) -> (allowed: bool)
    ensures
        can_submit_tag_request_spec(open, allowed),
{
    (0..MAX_OPEN_TAG_REQUESTS).contains(&open)
}

/// 問い合わせを新規に受け付けられるか判定する（1時間あたり最大60件）
pub fn can_accept_inquiry(count: i64) -> (allowed: bool)
    ensures
        can_accept_inquiry_spec(count, allowed),
{
    (0..MAX_HOURLY_INQUIRIES).contains(&count)
}

/// 同じ送信元から問い合わせを受け付けられるか判定する（1時間あたり最大5件）
pub fn can_accept_from_source(recent: usize) -> (allowed: bool)
    ensures
        can_accept_from_source_spec(recent, allowed),
{
    recent < MAX_HOURLY_INQUIRIES_PER_SOURCE
}

/// 画像ファイル数（1〜4枚）と代替テキスト欄数が一致するか判定する
pub fn image_fields_complete(files: usize, alt_fields: usize) -> (complete: bool)
    ensures
        image_fields_complete_spec(files, alt_fields, complete),
{
    (1..=MAX_IMAGES_PER_POST).contains(&files) && files == alt_fields
}

/// Classifies an incoming multipart field and returns its byte limit, rejecting duplicates or excess counts.
pub fn next_upload_field(
    name: &str,
    has_body: bool,
    has_language: bool,
    images: usize,
    alts: usize,
    tags: usize,
) -> (accepted: Option<(UploadField, usize)>)
    ensures
        accepted == next_upload_field_spec(name@, has_body, has_language, images, alts, tags),
{
    if name == "body" && !has_body {
        Some((UploadField::Body, MAX_POST_BODY_BYTES))
    } else if name == "language" && !has_language {
        Some((UploadField::Language, MAX_POST_BODY_BYTES))
    } else if name == "alt" && alts < MAX_IMAGES_PER_POST {
        Some((UploadField::Alt, MAX_ALT_BYTES))
    } else if name == "tag" && tags < MAX_TAGS_PER_POST {
        Some((UploadField::Tag, MAX_TAG_FIELD_BYTES))
    } else if name == "image" && images < MAX_IMAGES_PER_POST {
        Some((UploadField::Image, MAX_IMAGE_FILE_BYTES))
    } else {
        None
    }
}

/// チャンクを追加しても欄上限・リクエスト上限の両方に収まるか判定する
pub fn upload_chunk_fits(
    field: usize,
    total: usize,
    chunk: usize,
    field_limit: usize,
    request_limit: usize,
) -> (fits: bool)
    ensures
        upload_chunk_fits_spec(field, total, chunk, field_limit, request_limit, fits),
{
    field <= field_limit
        && total <= request_limit
        && chunk <= field_limit - field
        && chunk <= request_limit - total
}

/// 公開投稿として閲覧できるか判定する
pub fn public_post_visible(hidden: bool) -> (visible: bool)
    ensures
        public_post_visible_spec(hidden, visible),
{
    !hidden
}

/// ロックした投稿行が存在し公開中の場合だけ、通報・非表示を許可する
pub fn can_moderate_visible_post(locked_hidden: Option<bool>) -> (allowed: bool)
    ensures
        can_moderate_visible_post_spec(locked_hidden, allowed),
{
    match locked_hidden {
        Some(hidden) => public_post_visible(hidden),
        None => false,
    }
}

/// 公開一覧に投稿を含めるか判定する
pub fn listed_post_visible(hidden: bool, filter: Option<&str>, author: Option<&str>) -> (visible: bool)
    ensures
        listed_post_visible_spec(hidden, filter, author, visible),
{
    public_post_visible(hidden)
        && match (filter, author) {
            (None, _) => true,
            (Some(filter), Some(author)) => filter == author,
            _ => false,
        }
}

/// 未確認かつ対象投稿が非表示でないか判定する
pub fn pending_review(reviewed: bool, hidden: bool) -> (pending: bool)
    ensures
        pending_review_spec(reviewed, hidden, pending),
{
    !reviewed && public_post_visible(hidden)
}

/// ロックした通報・問い合わせ行が存在し未確認の場合だけ、確認済みにできる
pub fn can_complete_review(locked_reviewed: Option<bool>) -> (allowed: bool)
    ensures
        can_complete_review_spec(locked_reviewed, allowed),
{
    match locked_reviewed {
        Some(reviewed) => pending_review(reviewed, false),
        None => false,
    }
}

/// 画像の縦横サイズと展開後ピクセル数が上限内か判定する
pub fn image_dimensions_allowed(width: u32, height: u32) -> (allowed: bool)
    ensures
        image_dimensions_allowed_spec(width, height, allowed),
{
    if !(1..=MAX_IMAGE_DIMENSION).contains(&width) || !(1..=MAX_IMAGE_DIMENSION).contains(&height) {
        return false;
    }
    match width.checked_mul(height) {
        Some(pixels) => pixels <= MAX_IMAGE_PIXELS,
        None => false,
    }
}

/// 画像の長辺が保存上限（4,096px）を超えるか判定する
pub fn image_needs_downscale(width: u32, height: u32) -> (resize: bool)
    ensures
        image_needs_downscale_spec(width, height, resize),
{
    width > MAX_STORED_IMAGE_EDGE || height > MAX_STORED_IMAGE_EDGE
}

/// Alpha-composites an RGBA color channel onto a white (255) background without overflow.
pub fn composite_on_white(channel: u8, alpha: u8) -> (blended: u8)
    ensures
        blended as int == composite_on_white_spec(channel, alpha),
        alpha == 0 ==> blended == 255,
        alpha == 255 ==> blended == channel,
{
    let c = channel as u32;
    let a = alpha as u32;
    proof {
        assert(0 <= c && c <= 255 && 0 <= a && a <= 255);
        assert(c * a + 255 * (255 - a) + 127 <= 255 * 255 + 127) by (nonlinear_arith)
            requires
                0 <= c && c <= 255,
                0 <= a && a <= 255;
        assert((c * a + 255 * (255 - a) + 127) / 255 <= 255) by (nonlinear_arith)
            requires
                0 <= c * a + 255 * (255 - a) + 127,
                c * a + 255 * (255 - a) + 127 <= 255 * 255 + 127;
        if a == 255 {
            assert((c * 255 + 127) / 255 == c) by (nonlinear_arith)
                requires
                    0 <= c && c <= 255;
        }
    }
    ((c * a + 255 * (255 - a) + 127) / 255) as u8
}

/// 画像バリアント名（`thumb.jpg` / `full.jpg`）を判定する
pub fn image_variant(value: &str) -> (variant: Option<bool>)
    ensures
        image_variant_spec(value@, variant),
{
    if value == "thumb.jpg" {
        Some(true)
    } else if value == "full.jpg" {
        Some(false)
    } else {
        None
    }
}

} // verus!

#[cfg(test)]
mod spots {
    use super::*;
    use ::vstd::pervasive::runtime_assert;

    verus! {

    /// pdd_spot: member and admin roles stay separated and disabled roles report Restricted.
    #[test]
    fn spot_member_and_admin_role_separation() {
        let publish_role = required_role(RestrictedOperation::PublishPost);
        let hide_role = required_role(RestrictedOperation::HidePost);
        runtime_assert(has_enabled_role("member", true, publish_role));
        runtime_assert(!has_enabled_role("admin", true, publish_role));
        runtime_assert(has_enabled_role("admin", true, hide_role));
        let revoked_admin = account_status(Some("admin"), false, true);
        runtime_assert(matches!(revoked_admin, AccountStatus::Restricted));
        let withdrawn = account_status(None, false, true);
        runtime_assert(matches!(withdrawn, AccountStatus::Withdrawn));
    }

    /// pdd_refute: an admin identity must never satisfy the member role requirement for publishing.
    #[cfg(pdd_refute = "admin_publish_allowed")]
    #[test]
    fn refute_admin_cannot_publish_as_member() {
        let publish_role = required_role(RestrictedOperation::PublishPost);
        runtime_assert(has_enabled_role("admin", true, publish_role));
    }

    /// pdd_spot: registration lowercases valid ASCII IDs and blocks reserved or withdrawn accounts.
    #[test]
    fn spot_registration_lowercases_and_blocks_reserved_ids() {
        let mixed: [u8; 7] = [b'M', b'i', b'X', b'e', b'D', b'_', b'1'];
        let registered = registration_user_id(&mixed);
        match registered {
            Some(out) => {
                runtime_assert(out.len() == 7);
                runtime_assert(out[0] == b'm' && out[4] == b'd' && out[6] == b'1');
            }
            None => runtime_assert(false),
        }
        let upper_admin: [u8; 5] = [b'A', b'D', b'M', b'I', b'N'];
        proof {
            assert(lowercase_bytes_spec(upper_admin@) =~= seq![b'a', b'd', b'm', b'i', b'n']);
        }
        let blocked = registration_user_id(&upper_admin);
        runtime_assert(blocked.is_none());
        let leading_underscore: [u8; 4] = [b'_', b'a', b'b', b'c'];
        proof {
            assert(!user_id_byte_allowed(leading_underscore@[0], true));
        }
        runtime_assert(normalize_user_id(&leading_underscore).is_none());
        runtime_assert(!can_register(false, true));
    }

    /// pdd_refute: case-varied reserved identifiers such as ADMIN must never pass registration.
    #[cfg(pdd_refute = "uppercase_admin_registers")]
    #[test]
    fn refute_uppercase_admin_cannot_register() {
        let upper_admin: [u8; 5] = [b'A', b'D', b'M', b'I', b'N'];
        proof {
            assert(lowercase_bytes_spec(upper_admin@) =~= seq![b'a', b'd', b'm', b'i', b'n']);
        }
        let result = registration_user_id(&upper_admin);
        runtime_assert(result.is_some());
    }

    /// pdd_spot: owners can delete hidden posts, cannot retag hidden posts, and moderators act only on visible posts.
    #[test]
    fn spot_owner_post_permissions_and_moderation() {
        runtime_assert(owner_can_change_post("uid-1", "uid-1", true, true));
        runtime_assert(!owner_can_change_post("uid-1", "uid-1", true, false));
        runtime_assert(!owner_can_change_post("uid-2", "uid-1", false, true));
        runtime_assert(can_moderate_visible_post(Some(false)));
        runtime_assert(!can_moderate_visible_post(Some(true)));
        runtime_assert(!can_moderate_visible_post(None));
    }

    /// pdd_refute: hidden posts must reject tag edits even from their owner.
    #[cfg(pdd_refute = "hidden_post_tag_edit")]
    #[test]
    fn refute_owner_cannot_edit_tags_on_hidden_post() {
        runtime_assert(owner_can_change_post("uid-1", "uid-1", true, false));
    }

    /// pdd_spot: tag normalization deduplicates and sorts <= 10 IDs and rejects > 10 IDs.
    #[test]
    fn spot_normalize_tag_ids_sorts_and_deduplicates() {
        let raw: [u128; 3] = [20, 10, 20];
        let normalized = normalize_tag_ids(&raw);
        match normalized {
            Some(out) => {
                proof {
                    assert(raw@[0] == 20 && raw@[1] == 10);
                    assert(out@.contains(20u128));
                    assert(out@.contains(10u128));
                    let i10 = choose|i: int| 0 <= i < out@.len() && out@[i] == 10u128;
                    let i20 = choose|i: int| 0 <= i < out@.len() && out@[i] == 20u128;
                    assert(i10 < i20);
                    if out@.len() >= 3 {
                        assert(raw@.contains(out@[0]));
                        assert(raw@.contains(out@[1]));
                        assert(raw@.contains(out@[2]));
                        assert(out@[0] < out@[1] && out@[1] < out@[2]);
                    }
                }
                runtime_assert(out.len() == 2);
                runtime_assert(out[0] == 10 && out[1] == 20);
            }
            None => runtime_assert(false),
        }
        let too_many: [u128; 11] = [1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11];
        runtime_assert(normalize_tag_ids(&too_many).is_none());
        runtime_assert(all_tags_persisted(2, 2));
        runtime_assert(!all_tags_persisted(2, 1));
    }

    /// pdd_refute: duplicate tag IDs must be collapsed rather than preserved.
    #[cfg(pdd_refute = "duplicate_tags_kept")]
    #[test]
    fn refute_duplicate_tags_do_not_stay_duplicated() {
        let raw: [u128; 3] = [20, 10, 20];
        let normalized = normalize_tag_ids(&raw);
        match normalized {
            Some(out) => {
                proof {
                    if out@.len() >= 3 {
                        assert(raw@.contains(out@[0]));
                        assert(raw@.contains(out@[1]));
                        assert(raw@.contains(out@[2]));
                        assert(out@[0] < out@[1] && out@[1] < out@[2]);
                    }
                }
                runtime_assert(out.len() == 3);
            }
            None => runtime_assert(false),
        }
    }

    /// pdd_spot: daily post quota stops at the configured limit and multipart upload rejects duplicate or excess fields.
    #[test]
    fn spot_daily_quota_and_upload_limits() {
        runtime_assert(next_daily_count(19, 20) == Some(20));
        runtime_assert(next_daily_count(20, 20).is_none());
        match next_upload_field("body", false, false, 0, 0, 0) {
            Some((field, limit)) => {
                runtime_assert(matches!(field, UploadField::Body));
                runtime_assert(limit == 16_384);
            }
            None => runtime_assert(false),
        }
        runtime_assert(next_upload_field("body", true, false, 0, 0, 0).is_none());
        runtime_assert(next_upload_field("image", true, true, 4, 4, 0).is_none());
        runtime_assert(image_fields_complete(2, 2));
        runtime_assert(!image_fields_complete(0, 0));
        runtime_assert(upload_chunk_fits(4_000, 10_000, 96, 4_096, 40_128_000));
        runtime_assert(!upload_chunk_fits(4_000, 10_000, 97, 4_096, 40_128_000));
    }

    /// pdd_refute: a user already at the daily post limit must not reserve another slot.
    #[cfg(pdd_refute = "quota_exceeds_limit")]
    #[test]
    fn refute_daily_quota_cannot_exceed_limit() {
        let next = next_daily_count(20, 20);
        runtime_assert(next.is_some());
    }

    /// pdd_spot: withdrawal distinguishes local deletion, Firebase retry, idempotent completion, and recent Google auth.
    #[test]
    fn spot_withdrawal_and_auth_checks() {
        runtime_assert(matches!(withdrawal_action(Some("member"), None), Withdrawal::DeleteLocalData));
        runtime_assert(matches!(withdrawal_action(Some("admin"), None), Withdrawal::Reject));
        runtime_assert(matches!(withdrawal_action(None, Some(false)), Withdrawal::RetryFirebase));
        runtime_assert(matches!(withdrawal_action(None, Some(true)), Withdrawal::AlreadyFinished));
        runtime_assert(recent_authentication(1_000, 700));
        runtime_assert(!recent_authentication(1_000, 699));
        runtime_assert(firebase_claims_allowed(10, 10, false, 1_000, 950, 900, "google.com", false));
        runtime_assert(!firebase_claims_allowed(10, 10, false, 1_000, 950, 900, "password", false));
        runtime_assert(certificate_cache_ttl(100, 250) == 0);
        runtime_assert(certificate_cache_ttl(100_000, 100) == 86_400);
    }

    /// pdd_refute: authentication older than 300 seconds must not be accepted for withdrawal.
    #[cfg(pdd_refute = "stale_auth_accepted")]
    #[test]
    fn refute_stale_auth_rejected() {
        runtime_assert(recent_authentication(1_000, 699));
    }

    /// pdd_spot: inquiry email parser enforces one @ and a dotted domain, and tag catalog blocks only new tags at 100.
    #[test]
    fn spot_moderation_inquiry_and_tag_catalog() {
        let ok_mail: [u8; 19] = [
            b'c', b'o', b'n', b't', b'a', b'c', b't', b'@', b'e', b'x', b'a', b'm', b'p', b'l',
            b'e', b'.', b'c', b'o', b'm',
        ];
        proof {
            assert(ok_mail@[15] == b'.');
            assert(unique_at_with_dotted_domain(ok_mail@, 7));
        }
        runtime_assert(valid_inquiry_address(&ok_mail, false));
        let no_dot: [u8; 15] = [
            b'i', b'n', b'v', b'a', b'l', b'i', b'd', b'@', b'e', b'x', b'a', b'm', b'p', b'l',
            b'e',
        ];
        runtime_assert(!valid_inquiry_address(&no_dot, false));
        let two_at: [u8; 9] = [b'a', b'@', b'b', b'@', b'c', b'.', b'c', b'o', b'm'];
        proof {
            assert forall|at: int| !#[trigger] unique_at_with_dotted_domain(two_at@, at) by {
                if at == 1 {
                    assert(two_at@[3] == b'@');
                    assert(has_byte_in_range(two_at@, 2, 9, b'@'));
                } else if 1 < at && at < 9 {
                    assert(two_at@[1] == b'@');
                    assert(has_byte_in_range(two_at@, 0, at, b'@'));
                }
            };
        }
        runtime_assert(!valid_inquiry_address(&two_at, false));

        let name = TextMetrics { bytes: 5, graphemes: 5, contains_nul: false };
        runtime_assert(matches!(decide_tag_save(false, Some(99), name, name), TagSaveDecision::Insert));
        runtime_assert(matches!(decide_tag_save(false, Some(100), name, name), TagSaveDecision::TagLimit));
        runtime_assert(matches!(decide_tag_save(true, None, name, name), TagSaveDecision::Update));
        runtime_assert(can_complete_review(Some(false)));
        runtime_assert(!can_complete_review(Some(true)));
        runtime_assert(can_accept_inquiry(59));
        runtime_assert(!can_accept_inquiry(60));
        runtime_assert(can_accept_from_source(4));
        runtime_assert(!can_accept_from_source(5));
        runtime_assert(can_submit_tag_request(4));
        runtime_assert(!can_submit_tag_request(5));
    }

    /// pdd_refute: a member with five open tag requests must not add a sixth.
    #[cfg(pdd_refute = "tag_requests_exceed_limit")]
    #[test]
    fn refute_tag_requests_cannot_exceed_limit() {
        runtime_assert(can_submit_tag_request(5));
    }

    /// pdd_refute: one source must not send a sixth inquiry within an hour.
    #[cfg(pdd_refute = "source_exceeds_limit")]
    #[test]
    fn refute_source_cannot_exceed_limit() {
        runtime_assert(can_accept_from_source(5));
    }

    /// pdd_refute: creating a new basic tag when 100 tags already exist must not be permitted.
    #[cfg(pdd_refute = "tag_insert_at_hundred")]
    #[test]
    fn refute_new_tag_blocked_at_hundred() {
        let name = TextMetrics { bytes: 5, graphemes: 5, contains_nul: false };
        runtime_assert(matches!(decide_tag_save(false, Some(100), name, name), TagSaveDecision::Insert));
    }

    /// pdd_spot: post content, pagination cursor split, image pixel bounds, and white alpha compositing hold.
    #[test]
    fn spot_content_cursor_and_image_rules() {
        let body = TextMetrics { bytes: 24, graphemes: 24, contains_nul: false };
        let alts: [TextMetrics; 1] = [TextMetrics { bytes: 0, graphemes: 0, contains_nul: false }];
        runtime_assert(matches!(validate_post_content(false, body, "ja", &alts), PostContentCheck::Valid));
        let too_many_graphemes = TextMetrics { bytes: 4_004, graphemes: 1_001, contains_nul: false };
        runtime_assert(matches!(validate_post_content(false, too_many_graphemes, "ja", &alts), PostContentCheck::InvalidBody));

        let cursor: [u8; 5] = [b'a', b'b', b'|', b'c', b'd'];
        proof {
            assert(valid_cursor_split_spec(cursor@, 2usize));
        }
        match cursor_split_index(&cursor) {
            Some(idx) => runtime_assert(idx == 2),
            None => runtime_assert(false),
        }
        let edge_cursor: [u8; 3] = [b'|', b'c', b'd'];
        proof {
            assert forall|idx: usize| !#[trigger] valid_cursor_split_spec(edge_cursor@, idx) by {
                if 1 <= idx && (idx as int) + 1 < edge_cursor@.len() {
                    assert(edge_cursor@[0] == b'|');
                }
            };
        }
        runtime_assert(cursor_split_index(&edge_cursor).is_none());

        runtime_assert(image_dimensions_allowed(6_000, 4_000));
        runtime_assert(!image_dimensions_allowed(6_000, 4_001));
        runtime_assert(image_needs_downscale(4_097, 1_000));
        runtime_assert(!image_needs_downscale(4_096, 4_096));
        runtime_assert(composite_on_white(42, 0) == 255);
        runtime_assert(composite_on_white(42, 255) == 42);
        proof {
            reveal_strlit("thumb.jpg");
            reveal_strlit("full.jpg");
            reveal_strlit("raw.png");
        }
        runtime_assert(matches!(image_variant("thumb.jpg"), Some(true)));
        runtime_assert(matches!(image_variant("full.jpg"), Some(false)));
        runtime_assert(image_variant("raw.png").is_none());
        let page = page_size(13);
        runtime_assert(page.0 == 12 && page.1);
    }

    /// pdd_spot: timeline keys use time first, then descending post ID, and exclude equal keys.
    #[test]
    fn timeline_order() {
        runtime_assert(timeline_key_precedes((2, 1), (1, 9)));
        runtime_assert(timeline_key_precedes((1, 9), (1, 1)));
        runtime_assert(!timeline_key_precedes((1, 1), (1, 1)));
        runtime_assert(!timeline_key_precedes((1, 1), (1, 9)));
    }

    /// pdd_refute: a repeated key must never cross the timeline cursor.
    #[cfg(pdd_refute = "timeline_includes_cursor")]
    #[test]
    fn refute_timeline_includes_cursor() {
        runtime_assert(timeline_key_precedes((1, 1), (1, 1)));
    }

    /// pdd_refute: a fully transparent pixel composited on white must never remain black.
    #[cfg(pdd_refute = "transparent_not_white")]
    #[test]
    fn refute_transparent_pixel_must_become_white() {
        runtime_assert(composite_on_white(0, 0) == 0);
    }

    } // verus!
}
