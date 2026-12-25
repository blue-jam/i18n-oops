//! Executable API decisions. Database calls and wire types live outside this module.

#[cfg(verus_only)]
use vstd::prelude::*;

// Cargo compiles the same bodies. The parenthesized contracts are Verus-only.
#[cfg(not(verus_only))]
macro_rules! verus {
    ($($(#[$meta:meta])* pub enum $name:ident $body:tt)*) => {$(
        $(#[$meta])*
        pub enum $name $body
    )*};
    ($(
        $(#[$meta:meta])*
        pub fn $name:ident($($param:ident: $ty:ty),* $(,)?) -> ($result:ident: $out:ty)
        ensures ($($contract:tt)*) $body:block
    )*) => {$(
        $(#[$meta])*
        pub fn $name($($param: $ty),*) -> $out $body
    )*};
}

#[cfg(not(verus_only))]
macro_rules! verus_exec_expr {
    (while $index:ident < $bytes:ident.len() invariant ($($invariant:tt)*) decreases ($($measure:tt)*) $body:block) => {
        while $index < $bytes.len() $body
    };
}

verus! {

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
}

}

#[cfg(verus_only)]
verus! {

/// Letters and digits are allowed throughout. Separators require a position inside the ID.
pub open spec fn user_id_byte_allowed(byte: u8, at_edge: bool) -> bool {
    (b'0' <= byte && byte <= b'9') || (b'A' <= byte && byte <= b'Z') || (b'a' <= byte && byte <= b'z')
        || (!at_edge && (byte == b'-' || byte == b'_'))
}

}

verus! {

/// User operations require a member role. Inbox and moderation operations require admin.
pub fn required_role(operation: RestrictedOperation) -> (role: &'static str)
    ensures (
        (role@ == "member"@ <==> match operation {
            RestrictedOperation::PublishPost | RestrictedOperation::DeletePost | RestrictedOperation::SetPostTags
            | RestrictedOperation::UpdateProfile | RestrictedOperation::ReportPost => true,
            _ => false,
        }) && (role@ == "admin"@ <==> match operation {
            RestrictedOperation::ListReports | RestrictedOperation::ListInquiries | RestrictedOperation::HidePost
            | RestrictedOperation::DismissReport | RestrictedOperation::SaveTag | RestrictedOperation::CloseInquiry => true,
            _ => false,
        })
    )
{
    match operation {
        RestrictedOperation::PublishPost | RestrictedOperation::DeletePost | RestrictedOperation::SetPostTags
        | RestrictedOperation::UpdateProfile | RestrictedOperation::ReportPost => "member",
        RestrictedOperation::ListReports | RestrictedOperation::ListInquiries | RestrictedOperation::HidePost
        | RestrictedOperation::DismissReport | RestrictedOperation::SaveTag | RestrictedOperation::CloseInquiry => "admin",
    }
}

/// Accepts an enabled role only when its name matches the required role.
pub fn has_enabled_role(actual: &str, enabled: bool, required: &str) -> (allowed: bool)
    ensures (allowed == (enabled && actual@ == required@))
{
    enabled && actual == required
}

/// An existing identity takes priority over the withdrawal marker.
pub fn account_status(kind: Option<&str>, enabled: bool, withdrawn: bool) -> (status: AccountStatus)
    ensures (
        status == match kind {
            Some(role) if enabled && role@ == "member"@ => AccountStatus::Member,
            Some(role) if enabled && role@ == "admin"@ => AccountStatus::Admin,
            Some(_) => AccountStatus::Restricted,
            None if withdrawn => AccountStatus::Withdrawn,
            None => AccountStatus::Unregistered,
        }
    )
{
    match kind {
        Some(role) if has_enabled_role(role, enabled, "member") => AccountStatus::Member,
        Some(role) if has_enabled_role(role, enabled, "admin") => AccountStatus::Admin,
        Some(_) => AccountStatus::Restricted,
        None if withdrawn => AccountStatus::Withdrawn,
        None => AccountStatus::Unregistered,
    }
}

/// A new member can be created only for a UID without a role or withdrawal record.
pub fn can_register(has_identity: bool, has_withdrawal: bool) -> (allowed: bool)
    ensures (allowed == (!has_identity && !has_withdrawal))
{
    !has_identity && !has_withdrawal
}

/// Tags and deletion belong to the owner. Only deletion also allows hidden posts.
pub fn owner_can_change_post(actor: &str, owner: &str, hidden: bool, allow_hidden: bool) -> (allowed: bool)
    ensures (allowed == (actor@ == owner@ && (!hidden || allow_hidden)))
{
    actor == owner && (allow_hidden || !hidden)
}

/// Allows only the two publicly supported language codes.
pub fn supported_language(language: &str) -> (supported: bool)
    ensures (supported == (language@ == "ja"@ || language@ == "en"@))
{
    language == "ja" || language == "en"
}

/// The ID has 3 to 20 ASCII bytes, with letters or digits at both ends.
pub fn valid_user_id(bytes: &[u8]) -> (valid: bool)
    ensures (
        valid == (3 <= bytes@.len() && bytes@.len() <= 20
            && forall|i: int| 0 <= i < bytes@.len() ==> user_id_byte_allowed(#[trigger] bytes@[i], i == 0 || i == bytes@.len() - 1))
    )
{
    if !(3..=20).contains(&bytes.len()) {
        return false;
    }
    let mut index = 0;
    verus_exec_expr! {
        while index < bytes.len()
        invariant (
            3 <= bytes@.len() && bytes@.len() <= 20 && index <= bytes@.len()
            && forall|i: int| 0 <= i < index ==> user_id_byte_allowed(#[trigger] bytes@[i], i == 0 || i == bytes@.len() - 1)
        )
        decreases (bytes@.len() - index)
        {
            let byte = bytes[index];
            let alphanumeric = (byte as char).is_ascii_alphanumeric();
            let separator = index != 0 && index != bytes.len() - 1 && (byte == b'-' || byte == b'_');
            if !alphanumeric && !separator {
                return false;
            }
            index += 1;
        }
    }
    true
}

pub fn reserved_user_id(value: &str) -> (reserved: bool)
    ensures (
        reserved == (value@ == "admin"@ || value@ == "administrator"@ || value@ == "support"@
            || value@ == "operator"@ || value@ == "system"@ || value@ == "i18n-oops"@ || value@ == "i18n_oops"@)
    )
{
    value == "admin" || value == "administrator" || value == "support" || value == "operator"
        || value == "system" || value == "i18n-oops" || value == "i18n_oops"
}

/// Byte count and grapheme count are distinct limits.
pub fn text_within_limits(bytes: usize, graphemes: usize, contains_nul: bool,
    may_be_empty: bool, max_bytes: usize, max_graphemes: usize) -> (valid: bool)
    ensures (
        valid == ((may_be_empty || bytes > 0) && bytes <= max_bytes
            && graphemes <= max_graphemes && !contains_nul)
    )
{
    (may_be_empty || bytes != 0) && bytes <= max_bytes && graphemes <= max_graphemes && !contains_nul
}

/// The mail address check is structural. It makes no claim about delivery.
pub fn inquiry_address_allowed(bytes: usize, has_local: bool, dotted_domain: bool,
    has_extra_at: bool, has_space_or_control: bool) -> (allowed: bool)
    ensures (
        allowed == (bytes <= 254 && has_local && dotted_domain && !has_extra_at && !has_space_or_control)
    )
{
    bytes <= 254 && has_local && dotted_domain && !has_extra_at && !has_space_or_control
}

/// No future authentication time and no time more than five minutes old.
pub fn recent_authentication(now: u64, authenticated_at: u64) -> (recent: bool)
    ensures (recent == (authenticated_at <= now && now as int - authenticated_at as int <= 300))
{
    authenticated_at <= now && now - authenticated_at <= 300
}

/// A completed withdrawal is idempotent. A pending one retries only Firebase.
pub fn withdrawal_action(kind: Option<&str>, firebase_deleted: Option<bool>) -> (action: Withdrawal)
    ensures (
        action == match kind {
            Some(role) if role@ == "member"@ => Withdrawal::DeleteLocalData,
            Some(_) => Withdrawal::Reject,
            None => match firebase_deleted {
                Some(true) => Withdrawal::AlreadyFinished,
                Some(false) => Withdrawal::RetryFirebase,
                None => Withdrawal::Reject,
            },
        }
    )
{
    if let Some(role) = kind {
        return if role == "member" { Withdrawal::DeleteLocalData } else { Withdrawal::Reject };
    }
    match firebase_deleted {
        Some(true) => Withdrawal::AlreadyFinished,
        Some(false) => Withdrawal::RetryFirebase,
        None => Withdrawal::Reject,
    }
}

/// One reservation advances the counter by exactly one, up to the configured limit.
pub fn next_daily_count(current: i32, limit: i32) -> (next: Option<i32>)
    ensures (
        match next {
            Some(count) => 0 <= current && current < limit && count as int == current as int + 1 && count <= limit,
            None => current < 0 || current >= limit,
        }
    )
{
    if current >= 0 && current < limit { Some(current + 1) } else { None }
}

pub fn page_size(fetched: usize) -> (page: (usize, bool))
    ensures (
        page.0 <= 12 && page.0 <= fetched
            && (fetched <= 12 ==> page.0 == fetched)
            && (fetched > 12 ==> page.0 == 12)
            && (page.1 == (fetched > 12))
    )
{
    if fetched > 12 { (12, true) } else { (fetched, false) }
}

pub fn tag_selection_allowed(requested: usize) -> (allowed: bool)
    ensures (allowed == (requested <= 10))
{
    requested <= 10
}

pub fn can_add_basic_tag(count: i64) -> (allowed: bool)
    ensures (allowed == (0 <= count && count < 100))
{
    (0..100).contains(&count)
}

pub fn can_accept_inquiry(count: i64) -> (allowed: bool)
    ensures (allowed == (0 <= count && count < 60))
{
    (0..60).contains(&count)
}

/// At least one image, at most four, and exactly one alt-text field per image.
pub fn image_fields_complete(files: usize, alt_fields: usize) -> (complete: bool)
    ensures (complete == (1 <= files && files <= 4 && files == alt_fields))
{
    (1..=4).contains(&files) && files == alt_fields
}

/// Check both bounds before adding the chunk length to either counter.
pub fn upload_chunk_fits(field: usize, total: usize, chunk: usize,
    field_limit: usize, request_limit: usize) -> (fits: bool)
    ensures (
        fits == (field as int + chunk as int <= field_limit as int
            && total as int + chunk as int <= request_limit as int)
    )
{
    field <= field_limit && total <= request_limit
        && chunk <= field_limit - field && chunk <= request_limit - total
}

pub fn public_post_visible(hidden: bool) -> (visible: bool)
    ensures (visible == !hidden)
{
    !hidden
}

pub fn listed_post_visible(hidden: bool, filter: Option<&str>, author: Option<&str>) -> (visible: bool)
    ensures (
        visible == (!hidden && match filter {
            None => true,
            Some(filter) => match author {
                None => false,
                Some(author) => author@ == filter@,
            },
        })
    )
{
    public_post_visible(hidden) && match (filter, author) {
        (None, _) => true,
        (Some(filter), Some(author)) => filter == author,
        _ => false,
    }
}

pub fn pending_review(reviewed: bool, hidden: bool) -> (pending: bool)
    ensures (pending == (!reviewed && !hidden))
{
    !reviewed && public_post_visible(hidden)
}

pub fn image_dimensions_allowed(width: u32, height: u32) -> (allowed: bool)
    ensures (
        allowed == (0 < width && width <= 12_000 && 0 < height && height <= 12_000
            && width as int * height as int <= 24_000_000)
    )
{
    if !(1..=12_000).contains(&width) || !(1..=12_000).contains(&height) {
        return false;
    }
    match width.checked_mul(height) {
        Some(pixels) => pixels <= 24_000_000,
        None => false,
    }
}

/// true selects the thumbnail, false the full-size JPEG.
pub fn image_variant(value: &str) -> (variant: Option<bool>)
    ensures (
        (variant is Some <==> value@ == "thumb.jpg"@ || value@ == "full.jpg"@)
            && (variant == Some(true) <==> value@ == "thumb.jpg"@)
    )
{
    if value == "thumb.jpg" { Some(true) }
    else if value == "full.jpg" { Some(false) }
    else { None }
}

}
