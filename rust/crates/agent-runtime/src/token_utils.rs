//! 对齐 codex-rs `utils/string/src/truncate.rs` 的近似 token 估算与 UTF-8 边界截断。

use std::ops::Range;

const APPROX_BYTES_PER_TOKEN: usize = 4;

/// 保留字符串首尾并按中段替换标记的截断计划（标记不计入预算）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TextTruncation {
    pub removed: Range<usize>,
    pub marker: String,
}

impl TextTruncation {
    pub fn apply(&self, original: &str) -> String {
        let mut out =
            String::with_capacity(original.len() - self.removed.len() + self.marker.len());
        out.push_str(&original[..self.removed.start]);
        out.push_str(&self.marker);
        out.push_str(&original[self.removed.end..]);
        out
    }
}

/// 与 codex `approx_token_count` 相同：按 UTF-8 字节数向上取整，4 字节约 1 token。
pub fn approx_token_count(text: &str) -> usize {
    text.len()
        .saturating_add(APPROX_BYTES_PER_TOKEN.saturating_sub(1))
        / APPROX_BYTES_PER_TOKEN
}

pub const fn approx_bytes_for_tokens(tokens: usize) -> usize {
    tokens.saturating_mul(APPROX_BYTES_PER_TOKEN)
}

pub fn approx_tokens_from_byte_count(bytes: usize) -> u64 {
    let bytes_u64 = bytes as u64;
    bytes_u64.saturating_add((APPROX_BYTES_PER_TOKEN as u64).saturating_sub(1))
        / (APPROX_BYTES_PER_TOKEN as u64)
}

pub fn approx_tokens_from_byte_count_i64(bytes: usize) -> i64 {
    i64::try_from(approx_tokens_from_byte_count(bytes)).unwrap_or(i64::MAX)
}

/// 计划一次首尾保留的截断；字符边界之外的中间部分会被替换为
/// `…N tokens truncated…`，标记长度不计入 `max_tokens`。
pub fn plan_token_truncation(s: &str, max_tokens: usize) -> Option<TextTruncation> {
    let max_bytes = approx_bytes_for_tokens(max_tokens);
    if s.len() <= max_bytes {
        return None;
    }
    let (left_budget, right_budget) = split_budget(max_bytes);
    let removed =
        floor_char_boundary(s, left_budget)..ceil_char_boundary(s, s.len() - right_budget);
    let removed_tokens = approx_tokens_from_byte_count(s.len() - max_bytes);
    Some(TextTruncation {
        removed,
        marker: format!("…{removed_tokens} tokens truncated…"),
    })
}

fn split_budget(budget: usize) -> (usize, usize) {
    let left = budget / 2;
    (left, budget - left)
}

fn floor_char_boundary(s: &str, index: usize) -> usize {
    if index >= s.len() {
        return s.len();
    }
    let mut boundary = index;
    while boundary > 0 && !s.is_char_boundary(boundary) {
        boundary -= 1;
    }
    boundary
}

fn ceil_char_boundary(s: &str, index: usize) -> usize {
    if index >= s.len() {
        return s.len();
    }
    let mut boundary = index;
    while boundary < s.len() && !s.is_char_boundary(boundary) {
        boundary += 1;
    }
    boundary
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn approx_matches_codex_byte_rounding() {
        assert_eq!(approx_token_count(""), 0);
        assert_eq!(approx_token_count("abcd"), 1);
        assert_eq!(approx_token_count("abcde"), 2);
        assert_eq!(approx_tokens_from_byte_count(5), 2);
        assert_eq!(approx_bytes_for_tokens(3), 12);
    }

    #[test]
    fn truncation_keeps_head_and_tail_on_char_boundaries() {
        let text = "开头".repeat(100);
        let plan = plan_token_truncation(&text, 20).expect("应截断");
        let result = plan.apply(&text);
        assert!(result.starts_with("开头"));
        assert!(result.ends_with("开头"));
        assert!(result.contains("tokens truncated"));
        assert!(plan.removed.start <= plan.removed.end);
        assert!(text.is_char_boundary(plan.removed.start));
        assert!(text.is_char_boundary(plan.removed.end));
    }

    #[test]
    fn short_text_is_not_truncated() {
        assert!(plan_token_truncation("short", 20).is_none());
    }
}
