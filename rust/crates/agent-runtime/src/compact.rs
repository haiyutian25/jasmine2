//! 上下文压缩事件，以及生成模型摘要后的本地历史重建。

mod retention;
pub(crate) use retention::can_pin;
pub use retention::{
    RETAINED_MESSAGE_TOKEN_BUDGET, build_compacted_history, build_compacted_history_after_retry,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CompactionReason {
    Budget,
    ContextLimit,
    PostTurn,
    Manual,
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

/// 模型可能只复述交接前缀，没有提供摘要正文。
pub(crate) fn has_summary_body(text: &str) -> bool {
    let text = text.trim();
    !text.is_empty() && text != SUMMARY_PREFIX
}

/// codex 的摘要正文格式：`{SUMMARY_PREFIX}\n{summary_suffix}`。
pub fn format_summary_text(summary_suffix: &str) -> String {
    format!("{SUMMARY_PREFIX}\n{summary_suffix}")
}

#[cfg(test)]
mod tests {
    use super::*;
    use agent_protocol::{Message, Role};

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
    fn empty_summary_keeps_the_previous_context_intact() {
        let history = [
            user(&format_summary_text("older")),
            user("hi"),
            assistant("answer"),
        ];
        for summary in ["", "  ", SUMMARY_PREFIX, &format_summary_text("  ")] {
            assert_eq!(build_compacted_history(&history, summary), history);
        }
    }
}
