use unicode_segmentation::UnicodeSegmentation;

use crate::api_policy;

pub fn short_text(value: &str, graphemes: usize, bytes: usize) -> bool {
    value.len() <= bytes
        && api_policy::text_within_limits(
            value.len(),
            value.graphemes(true).count(),
            value.contains('\0'),
            false,
            bytes,
            graphemes,
        )
}
