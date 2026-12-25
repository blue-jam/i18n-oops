use unicode_segmentation::UnicodeSegmentation;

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

pub fn short_text(value: &str, graphemes: usize, bytes: usize) -> bool {
    let metrics = bounded_metrics(value, bytes);
    api_policy::text_within_limits(
        metrics.bytes,
        metrics.graphemes,
        metrics.contains_nul,
        false,
        bytes,
        graphemes,
    )
}
