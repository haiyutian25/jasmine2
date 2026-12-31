//! 上下文预算与自动压缩阈值。
//!
//! 对齐 codex-rs：
//! - `protocol/src/openai_models.rs` 的 `ModelInfo::auto_compact_token_limit`
//!   （上下文窗口 90% 与显式配置取较小值）；
//! - `core/src/session/context_window.rs` 的 `ContextWindowTokenStatus`。
//!
//! 自动压缩的计数范围和模型可用窗口独立计算，默认统计整段上下文。

use crate::token_utils::approx_tokens_from_byte_count_i64;
use agent_core::ToolSpec;
use agent_protocol::Message;

/// codex `ModelInfo::auto_compact_token_limit`：默认取上下文窗口的 90%，
/// 显式配置更小时取配置值；没有上下文窗口时仅使用显式配置。
pub fn auto_compact_token_limit(
    context_window: Option<i64>,
    configured_limit: Option<i64>,
) -> Option<i64> {
    let context_limit = context_window.filter(|&w| w > 0).map(|w| percent(w, 90));
    let configured_limit = configured_limit.filter(|&limit| limit > 0);
    match (context_limit, configured_limit) {
        (Some(context_limit), Some(configured_limit)) => Some(configured_limit.min(context_limit)),
        (Some(context_limit), None) => Some(context_limit),
        (None, configured_limit) => configured_limit,
    }
}

/// `limit` 内剩余可用 token，至少为 0。
pub fn tokens_remaining(limit: Option<i64>, used: i64) -> Option<i64> {
    limit.map(|limit| limit.saturating_sub(used).max(0))
}

fn percent(value: i64, percentage: u8) -> i64 {
    (i128::from(value) * i128::from(percentage.min(100)) / 100) as i64
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub enum AutoCompactTokenLimitScope {
    #[default]
    Total,
    /// 只统计本窗口首次请求输入之后的增量。
    BodyAfterPrefix,
}

/// 与 codex 的窗口设置一致。默认保留 5% 窗口余量，不在回合结束后主动压缩。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ContextBudgetPolicy {
    pub scope: AutoCompactTokenLimitScope,
    pub effective_context_window_percent: u8,
    pub post_turn_compact_threshold_percent: u8,
}

impl Default for ContextBudgetPolicy {
    fn default() -> Self {
        Self {
            scope: AutoCompactTokenLimitScope::Total,
            effective_context_window_percent: 95,
            post_turn_compact_threshold_percent: 0,
        }
    }
}

/// 当前上下文预算状态（对应 codex `ContextWindowTokenStatus` 的核心字段）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContextWindowTokenStatus {
    /// 当前活跃上下文 token 数。
    pub active_context_tokens: i64,
    /// 计入自动压缩上限的 token 数；可按整个窗口或前缀之后的增量统计。
    pub auto_compact_scope_tokens: i64,
    /// 自动压缩上限：默认上下文窗口的 90%，可被显式配置压低。
    pub auto_compact_scope_limit: Option<i64>,
    /// 完整上下文窗口硬上限。
    pub full_context_window_limit: Option<i64>,
    /// 两个上限中剩余量的较小值。
    pub base_window_tokens_remaining: Option<i64>,
    pub full_context_window_limit_reached: bool,
    pub token_limit_reached: bool,
    pub turn_end_compaction_threshold_reached: bool,
}

impl ContextWindowTokenStatus {
    /// 追加 `tokens` 后是否达到上限（codex `input_reaches_limit`）。
    pub fn input_reaches_limit(&self, tokens: i64, already_compacted: bool) -> bool {
        let tokens = tokens.max(0);
        let full_window_reached = self
            .full_context_window_limit
            .is_some_and(|limit| self.active_context_tokens.saturating_add(tokens) >= limit);
        // A second summary cannot make the pending text itself smaller.
        let skip_scope = already_compacted
            && self
                .auto_compact_scope_limit
                .is_some_and(|limit| tokens >= limit);
        full_window_reached
            || (!skip_scope
                && self.auto_compact_scope_limit.is_some_and(|limit| {
                    self.auto_compact_scope_tokens.saturating_add(tokens) >= limit
                }))
    }
}

/// 计算上下文预算状态。`configured_auto_compact` 为显式配置的自动压缩上限
/// （`None` 时使用上下文窗口的 90%）。
pub fn context_window_token_status(
    context_window: Option<i64>,
    configured_auto_compact: Option<i64>,
    active_context_tokens: i64,
) -> ContextWindowTokenStatus {
    ContextBudgetPolicy::default().status(
        context_window,
        configured_auto_compact,
        active_context_tokens,
        None,
    )
}

impl ContextBudgetPolicy {
    pub fn status(
        self,
        context_window: Option<i64>,
        configured_auto_compact: Option<i64>,
        active_context_tokens: i64,
        prefill_input_tokens: Option<i64>,
    ) -> ContextWindowTokenStatus {
        let active_context_tokens = active_context_tokens.max(0);
        let full_context_window_limit = context_window
            .filter(|&w| w > 0)
            .map(|w| percent(w, self.effective_context_window_percent));
        let default_limit = auto_compact_token_limit(context_window, configured_auto_compact);
        let (auto_compact_scope_tokens, auto_compact_scope_limit) = match self.scope {
            AutoCompactTokenLimitScope::Total => (active_context_tokens, default_limit),
            AutoCompactTokenLimitScope::BodyAfterPrefix => (
                active_context_tokens
                    .saturating_sub(prefill_input_tokens.unwrap_or(active_context_tokens))
                    .max(0),
                configured_auto_compact
                    .filter(|&limit| limit > 0)
                    .or(default_limit),
            ),
        };
        let base_window_tokens_remaining = [
            tokens_remaining(auto_compact_scope_limit, auto_compact_scope_tokens),
            tokens_remaining(full_context_window_limit, active_context_tokens),
        ]
        .into_iter()
        .flatten()
        .min();
        let full_context_window_limit_reached =
            full_context_window_limit.is_some_and(|limit| active_context_tokens >= limit);
        let token_limit_reached = auto_compact_scope_limit
            .is_some_and(|limit| auto_compact_scope_tokens >= limit)
            || full_context_window_limit_reached;
        let post_turn = self.post_turn_compact_threshold_percent;
        let turn_end_compaction_threshold_reached = post_turn > 0
            && (token_limit_reached
                || full_context_window_limit.is_some_and(|limit| {
                    i128::from(active_context_tokens) * 100
                        >= i128::from(limit) * i128::from(post_turn)
                }));
        ContextWindowTokenStatus {
            active_context_tokens,
            auto_compact_scope_tokens,
            auto_compact_scope_limit,
            full_context_window_limit,
            base_window_tokens_remaining,
            full_context_window_limit_reached,
            token_limit_reached,
            turn_end_compaction_threshold_reached,
        }
    }
}

/// 模型可见字节数的近似 token 数，供缺失供应商用量时估算请求体积。
pub fn approximate_tokens(bytes: usize) -> i64 {
    approx_tokens_from_byte_count_i64(bytes)
}

fn estimate_message_bytes(message: &Message) -> usize {
    let mut bytes = message
        .content
        .len()
        .saturating_add(message.tool_call_id.as_deref().map_or(0, str::len));
    if message.is_standalone_tool_output() {
        bytes = bytes.saturating_add(message.context.key.as_deref().map_or(0, str::len));
    }
    if let Some(reasoning) = message.reasoning_content.as_deref() {
        bytes = bytes.saturating_add(reasoning.len());
    }
    for call in &message.tool_calls {
        bytes = bytes
            .saturating_add("functions".len())
            .saturating_add(call.name.len())
            .saturating_add(call.arguments.len());
    }
    bytes.saturating_add(crate::compact_media::estimate_media_bytes(message))
}

pub(crate) fn estimate_message_tokens(message: &Message) -> i64 {
    approximate_tokens(estimate_message_bytes(message))
}

pub(crate) fn estimate_request_tokens(messages: &[Message], tools: &[ToolSpec]) -> i64 {
    let message_bytes = messages.iter().fold(0usize, |total, message| {
        total.saturating_add(estimate_message_bytes(message))
    });
    let tool_bytes = tools.iter().fold(0usize, |total, tool| {
        total.saturating_add(
            tool.name
                .len()
                .saturating_add(tool.description.len())
                .saturating_add(tool.parameters.canonical_string().len())
                .saturating_add(16),
        )
    });
    approximate_tokens(message_bytes.saturating_add(tool_bytes))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn auto_compact_limit_is_ninety_percent_or_configured_minimum() {
        assert_eq!(auto_compact_token_limit(Some(100_000), None), Some(90_000));
        assert_eq!(
            auto_compact_token_limit(Some(100_000), Some(80_000)),
            Some(80_000)
        );
        assert_eq!(
            auto_compact_token_limit(Some(100_000), Some(95_000)),
            Some(90_000)
        );
        assert_eq!(auto_compact_token_limit(None, Some(50_000)), Some(50_000));
        assert_eq!(auto_compact_token_limit(None, None), None);
    }

    #[test]
    fn status_reports_remaining_and_thresholds() {
        let status = context_window_token_status(Some(100_000), None, 30_000);
        assert_eq!(status.auto_compact_scope_limit, Some(90_000));
        assert_eq!(status.base_window_tokens_remaining, Some(60_000));
        assert!(!status.token_limit_reached);
        assert!(status.input_reaches_limit(60_000, false));
        assert!(!status.input_reaches_limit(59_999, false));

        let reached = context_window_token_status(Some(100_000), None, 90_000);
        assert!(reached.token_limit_reached);
        assert!(!reached.full_context_window_limit_reached);
        assert_eq!(reached.base_window_tokens_remaining, Some(0));

        let full = context_window_token_status(Some(100_000), Some(120_000), 100_000);
        assert_eq!(full.auto_compact_scope_limit, Some(90_000));
        assert!(full.full_context_window_limit_reached);
        assert!(full.token_limit_reached);

        let none = context_window_token_status(None, None, 500);
        assert_eq!(none.base_window_tokens_remaining, None);
        assert!(!none.token_limit_reached);
    }

    #[test]
    fn already_compacted_skips_scope_when_pending_exceeds_limit() {
        let status = context_window_token_status(Some(100_000), None, 1_000);
        assert!(!status.input_reaches_limit(93_000, true));
        assert!(status.input_reaches_limit(100_000, true));
    }

    #[test]
    fn prefix_scope_never_bypasses_the_usable_window() {
        let policy = ContextBudgetPolicy {
            scope: AutoCompactTokenLimitScope::BodyAfterPrefix,
            post_turn_compact_threshold_percent: 80,
            ..Default::default()
        };
        let status = policy.status(Some(100_000), Some(20_000), 80_000, Some(75_000));
        assert_eq!(status.auto_compact_scope_tokens, 5_000);
        assert_eq!(status.base_window_tokens_remaining, Some(15_000));
        assert!(!status.token_limit_reached);
        assert!(status.turn_end_compaction_threshold_reached);
        assert!(status.input_reaches_limit(15_000, false));
        let full = policy.status(Some(100_000), Some(99_000), 95_000, Some(90_000));
        assert_eq!(full.auto_compact_scope_limit, Some(99_000));
        assert!(full.full_context_window_limit_reached && full.token_limit_reached);
        assert_eq!(
            auto_compact_token_limit(Some(i64::MAX), None),
            Some(8_301_034_833_169_298_226)
        );
        assert_eq!(auto_compact_token_limit(Some(-1), Some(0)), None);
    }

    #[test]
    fn tokens_remaining_never_negative() {
        assert_eq!(tokens_remaining(Some(10), 4), Some(6));
        assert_eq!(tokens_remaining(Some(10), 14), Some(0));
        assert_eq!(tokens_remaining(None, 14), None);
    }
}
