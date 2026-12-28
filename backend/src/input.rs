use unicode_segmentation::UnicodeSegmentation;
use vstd::prelude::*;

use crate::api_policy::{self, TextMetrics};

pub fn bounded_metrics(value: &str, max_bytes: usize) -> TextMetrics {
    if value.len() > max_bytes {
        TextMetrics {
            bytes: value.len(),
            graphemes: 0,
            contains_nul: false,
        }
    } else {
        TextMetrics {
            bytes: value.len(),
            graphemes: value.graphemes(true).count(),
            contains_nul: value.contains('\0'),
        }
    }
}

/// Characters that show nothing by themselves, though some join or vary their neighbours.
fn is_invisible(character: char) -> bool {
    matches!(
        character,
        '\u{00AD}' | '\u{034F}' | '\u{115F}' | '\u{1160}' | '\u{17B4}' | '\u{17B5}'
            | '\u{180B}'..='\u{180F}' | '\u{200B}'..='\u{200D}' | '\u{2060}'..='\u{2065}'
            | '\u{206A}'..='\u{206F}' | '\u{2800}' | '\u{3164}' | '\u{FE00}'..='\u{FE0F}'
            | '\u{FEFF}' | '\u{FFA0}' | '\u{FFF0}'..='\u{FFF8}' | '\u{1D173}'..='\u{1D17A}'
            | '\u{E0000}'..='\u{E0FFF}'
    )
}

/// Line breaks, controls and bidirectional controls, which can reorder the text around a name.
fn disrupts_layout(character: char) -> bool {
    character.is_control()
        || matches!(
            character,
            '\u{061C}' | '\u{200E}' | '\u{200F}' | '\u{2028}' | '\u{2029}'
                | '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}'
        )
}

/// A name that stays on its own line and shows something.
fn is_plain_name(value: &str) -> bool {
    !value.chars().any(disrupts_layout)
        && value
            .chars()
            .any(|character| !character.is_whitespace() && !is_invisible(character))
}

verus! {

pub uninterp spec fn metrics_of(value: Seq<char>, max_bytes: usize) -> TextMetrics;

pub uninterp spec fn trim_of(value: Seq<char>) -> Seq<char>;

pub uninterp spec fn bytes_of(value: Seq<char>) -> Seq<u8>;

pub uninterp spec fn text_of(bytes: Seq<u8>) -> Seq<char>;

/// 改行・制御文字・双方向制御文字を含まず、目に見える文字がある
pub uninterp spec fn plain_name(value: Seq<char>) -> bool;

/// 前後の空白を除いた長さが上限内で、空でなく、NUL を含まない
pub open spec fn short_text_ok(value: Seq<char>, graphemes: usize, bytes: usize) -> bool {
    let metrics = metrics_of(value, bytes);
    metrics.bytes > 0 && metrics.bytes <= bytes && metrics.graphemes <= graphemes && !metrics.contains_nul
}

// TRUSTED: counts bytes and Unicode graphemes with unicode-segmentation.
#[verifier::external_body]
pub fn text_metrics(value: &str, max_bytes: usize) -> (metrics: TextMetrics)
    ensures
        metrics == metrics_of(value@, max_bytes),
{
    bounded_metrics(value, max_bytes)
}

// TRUSTED: str::trim.
#[verifier::external_body]
pub fn trimmed(value: &str) -> (result: &str)
    ensures
        result@ == trim_of(value@),
{
    value.trim()
}

// TRUSTED: str::trim leaves nothing exactly when the value is only whitespace.
#[verifier::external_body]
pub fn is_blank(value: &str) -> (blank: bool)
    ensures
        blank == (trim_of(value@).len() == 0),
{
    value.trim().is_empty()
}

// TRUSTED: char::is_whitespace and char::is_control over the value.
#[verifier::external_body]
pub fn has_space_or_control(value: &str) -> (found: bool) {
    value.chars().any(|c| c.is_whitespace() || c.is_control())
}

// TRUSTED: is_plain_name checks the characters; the integration test covers each kind.
#[verifier::external_body]
pub fn is_plain(value: &str) -> (plain: bool)
    ensures
        plain == plain_name(value@),
{
    is_plain_name(value)
}

// TRUSTED: str::as_bytes.
#[verifier::external_body]
pub fn bytes(value: &str) -> (result: &[u8])
    ensures
        result@ == bytes_of(value@),
{
    value.as_bytes()
}

// TRUSTED: String::from_utf8. A valid user ID is ASCII, so it always decodes.
#[verifier::external_body]
pub fn utf8(value: Vec<u8>) -> (result: Option<String>)
    ensures
        crate::api_policy_spec::valid_user_id_spec(value@) ==> result is Some,
        result matches Some(text) ==> text@ == text_of(value@),
{
    String::from_utf8(value).ok()
}

pub fn short_text(value: &str, graphemes: usize, bytes: usize) -> (ok: bool)
    ensures
        ok == short_text_ok(value@, graphemes, bytes),
{
    let metrics = text_metrics(value, bytes);
    api_policy::text_within_limits(
        metrics.bytes,
        metrics.graphemes,
        metrics.contains_nul,
        false,
        bytes,
        graphemes,
    )
}

} // verus!
