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

verus! {

pub uninterp spec fn metrics_of(value: Seq<char>, max_bytes: usize) -> TextMetrics;

pub uninterp spec fn trim_of(value: Seq<char>) -> Seq<char>;

pub uninterp spec fn bytes_of(value: Seq<char>) -> Seq<u8>;

pub uninterp spec fn text_of(bytes: Seq<u8>) -> Seq<char>;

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
