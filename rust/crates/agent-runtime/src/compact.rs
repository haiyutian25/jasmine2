//! 上下文压缩（对齐 codex-rs `core/src/compact.rs` 的本地摘要压缩）。
//!
//! 压缩请求把 `SUMMARIZATION_PROMPT` 追加到历史末尾并交给模型生成交接摘要；
//! 成功后只保留最近 20,000 估算 token 内的真实用户消息，再追加带
//! `SUMMARY_PREFIX` 的摘要作为新的上下文。压缩请求遇到上下文超限时，
//! 从最旧的历史项开始移除后重试。

use crate::token_utils::{approx_token_count, plan_token_truncation};
use agent_protocol::{Message, Role};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CompactionReason {
    Budget,
    ContextLimit,
    PostTurn,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CompactionPhase {
    Started,
    Progress,
    Retrying,
    Completed,
    Failed,
    Cancelled,
}

/// 同一回合按 id 更新。窗口用量包含工具和待处理输入，消息数不含 system。
/// 进度事件只上报摘要字符数，完成事件附带实际摘要正文，摘要不进入聊天流。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CompactionEvent {
    pub id: i64,
    pub reason: CompactionReason,
    pub phase: CompactionPhase,
    pub before_tokens: i64,
    pub after_tokens: Option<i64>,
    pub context_size: Option<i64>,
    pub before_messages: usize,
    pub after_messages: Option<usize>,
    pub summary_chars: usize,
    pub summary: Option<String>,
    pub retries: u32,
}

/// codex `codex_prompts::SUMMARIZATION_PROMPT`（prompts/templates/compact/prompt.md）。
pub const SUMMARIZATION_PROMPT: &str = include_str!("../templates/compact/prompt.md");

/// codex 的交接摘要前缀。
pub const SUMMARY_PREFIX: &str = include_str!("../templates/compact/summary_prefix.md");

/// 用户原文保留上限。
pub const COMPACT_USER_MESSAGE_MAX_TOKENS: usize = 20_000;

/// 判断一条消息是否为压缩摘要消息。
pub fn is_summary_message(message: &str) -> bool {
    message
        .strip_prefix(SUMMARY_PREFIX)
        .is_some_and(|rest| rest.starts_with('\n'))
}

/// codex 的摘要正文格式：`{SUMMARY_PREFIX}\n{summary_suffix}`。
pub fn format_summary_text(summary_suffix: &str) -> String {
    format!("{SUMMARY_PREFIX}\n{summary_suffix}")
}

/// 对齐 codex `build_compacted_history`：
/// - 只保留真实用户消息（跳过旧摘要），从最新往前取，总预算 20,000 估算 token；
/// - 超出剩余预算的边界用户消息按 codex 的 `plan_token_truncation` 保留首尾并加截断标记；
/// - 保留消息按原顺序排列，最后追加压缩摘要（role=user）。
pub fn build_compacted_history(messages: &[Message], summary_text: &str) -> Vec<Message> {
    let mut history = Vec::new();
    let mut remaining = COMPACT_USER_MESSAGE_MAX_TOKENS;
    for message in messages.iter().rev() {
        if remaining == 0 {
            break;
        }
        if message.role != Role::User || is_summary_message(&message.content) {
            continue;
        }
        let tokens = approx_token_count(&message.content);
        let item = if let Some(plan) = plan_token_truncation(&message.content, remaining) {
            Message {
                content: plan.apply(&message.content),
                timestamp_ms: message.timestamp_ms,
                ..Message::user("")
            }
        } else {
            message.clone()
        };
        history.push(item);
        remaining = remaining.saturating_sub(tokens);
    }
    history.reverse();
    let summary_text = if summary_text.is_empty() {
        "(no summary available)"
    } else {
        summary_text
    };
    history.push(Message::user(summary_text));
    history
}

#[cfg(test)]
mod tests {
    use super::*;

    fn user(content: &str) -> Message {
        Message::user(content)
    }

    fn assistant(content: &str) -> Message {
        Message::assistant(content)
    }

    #[test]
    fn prompts_match_codex_templates() {
        assert!(
            SUMMARIZATION_PROMPT.starts_with("You are performing a CONTEXT CHECKPOINT COMPACTION.")
        );
        assert!(SUMMARIZATION_PROMPT.contains("Be concise, structured, and focused"));
        assert!(SUMMARY_PREFIX.starts_with("Another language model started to solve this problem"));
        assert!(SUMMARY_PREFIX.ends_with("assist with your own analysis:"));
        let summary = format_summary_text("done");
        assert_eq!(summary, format!("{SUMMARY_PREFIX}\ndone"));
        assert!(is_summary_message(&summary));
        assert!(!is_summary_message("done"));
    }

    #[test]
    fn keeps_recent_real_user_messages_and_appends_summary_last() {
        let messages = vec![
            Message::system("sys"),
            user("first"),
            assistant("answer"),
            Message::tool_result("call_1", "tool output"),
            user("second"),
            user(&format_summary_text("old summary")),
            assistant("latest"),
        ];
        let compacted = build_compacted_history(&messages, &format_summary_text("new summary"));
        assert_eq!(compacted.len(), 3);
        assert_eq!(compacted[0].role, Role::User);
        assert_eq!(compacted[0].content, "first");
        assert_eq!(compacted[1].content, "second");
        assert_eq!(compacted[2].role, Role::User);
        assert_eq!(compacted[2].content, format_summary_text("new summary"));
        assert!(is_summary_message(&compacted[2].content));
    }

    #[test]
    fn budget_drops_old_messages_and_truncates_boundary() {
        // 20,000 估算 token ≈ 80,000 字节；每条 50,000 字节 ≈ 12,500 token。
        let big = "a".repeat(50_000);
        let messages = vec![user(&big), user("middle"), user(&big), user(&big)];
        let compacted = build_compacted_history(&messages, "summary");
        // 最新一条占 12,500，剩余 7,500 留给前一条并截断；更早的丢弃。
        assert_eq!(compacted.len(), 3);
        assert!(compacted[0].content.contains("tokens truncated"));
        assert_eq!(compacted[1].content, big);
        assert_eq!(compacted[2].content, "summary");
    }

    #[test]
    fn empty_summary_uses_placeholder() {
        let compacted = build_compacted_history(&[user("hi")], "");
        assert_eq!(compacted.last().unwrap().content, "(no summary available)");
    }
}
