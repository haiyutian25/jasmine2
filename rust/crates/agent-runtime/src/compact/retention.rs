//! 用源位置选取，避免文本、调用 ID 相同的两条消息互相覆盖。
//! 本地压缩分别计算固定项和用户原文；换窗仅保留上下文及指定项。

use super::{COMPACT_USER_MESSAGE_MAX_TOKENS, is_summary_message};
use crate::compact_media::{media_tokens, requires_media_boundary, text_content};
use crate::context_budget::estimate_message_tokens;
use crate::token_utils::{approx_token_count, plan_token_truncation};
use agent_protocol::context::ContextKind;
use agent_protocol::{MediaPart, Message, Role};
use std::collections::{BTreeMap, HashSet};

mod fragments;
mod text;
use fragments::is_real_user;
use text::{local_text, truncate};

pub const RETAINED_MESSAGE_TOKEN_BUDGET: usize = 64_000;
const MAX_RETAINED_AGENT_MESSAGE_TOKENS: usize = 10_000;

type Selected = BTreeMap<usize, Message>;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RetentionPolicy {
    pub retain_client_developer_messages: bool,
    pub retain_client_tool_outputs: bool,
}

impl Default for RetentionPolicy {
    fn default() -> Self {
        Self {
            retain_client_developer_messages: false,
            retain_client_tool_outputs: true,
        }
    }
}

impl RetentionPolicy {
    fn retain_client(self, message: &Message) -> bool {
        let meta = &message.context;
        meta.retain_across_windows.unwrap_or_else(|| {
            meta.client_authored
                && match meta.kind {
                    ContextKind::Developer => self.retain_client_developer_messages,
                    ContextKind::ToolOutput => {
                        self.retain_client_tool_outputs && message.is_standalone_tool_output()
                    }
                    _ => false,
                }
        })
    }
}

fn item_tokens(message: &Message) -> usize {
    usize::try_from(estimate_message_tokens(message)).unwrap_or(usize::MAX)
}

// Delivery is recorded by ordinary inference. Neither a compaction response nor
// an assistant item restored from a transcript proves an input was sampled.
fn pending_mail(messages: &[Message], dropped: usize) -> Option<usize> {
    messages
        .iter()
        .enumerate()
        .skip(dropped)
        .find_map(|(i, m)| (m.context.kind == ContextKind::Agent && m.context.pending).then_some(i))
}

// A multipart message can start with a text part instead of the shorthand
// content field. Do not classify text following an image as the envelope.
fn agent_header(message: &Message) -> &str {
    if message.content.is_empty()
        && let Some(MediaPart::Text { text }) = message.media.first()
    {
        return text;
    }
    &message.content
}

fn is_agent_input(message: &Message) -> bool {
    message.context.kind == ContextKind::Agent
        && !agent_header(message).starts_with("Message Type: FINAL_ANSWER\n")
}

fn is_input(message: &Message) -> bool {
    is_real_user(message)
        || is_agent_input(message)
        || (message.is_standalone_tool_output()
            && message
                .context
                .retain_across_windows
                .unwrap_or(message.context.client_authored))
}

/// 本地压缩先保留完整固定项，再从最新向前取 20k 用户文本。
pub fn build_compacted_history(messages: &[Message], summary_text: &str) -> Vec<Message> {
    build_compacted_history_after_retry(messages, summary_text, 0)
}

/// dropped 仅指压缩重试从旧历史移除的条数，不计系统指令、提示词及本轮待处理输入。
pub fn build_compacted_history_after_retry(
    messages: &[Message],
    summary_text: &str,
    dropped: usize,
) -> Vec<Message> {
    let mut selected = select(messages, RETAINED_MESSAGE_TOKEN_BUDGET, |m| {
        m.context.is_pinned()
    });
    let mut remaining = COMPACT_USER_MESSAGE_MAX_TOKENS;
    for (i, m) in messages.iter().enumerate().rev() {
        if remaining == 0 {
            break;
        }
        if selected.contains_key(&i) || !is_real_user(m) {
            continue;
        }
        // 普通用户仅保留文本和对应的来源信息，不克隆或保留附件、音频转写。
        let mut context = m.context.clone();
        let text = text_content(m);
        let tokens = approx_token_count(&text);
        let plan = plan_token_truncation(&text, remaining);
        context.incomplete |= plan.is_some();
        let (content, media) = local_text(m, plan);
        selected.insert(
            i,
            Message {
                timestamp_ms: m.timestamp_ms,
                context,
                media,
                ..Message::user(content)
            },
        );
        remaining = remaining.saturating_sub(tokens);
    }

    // 压缩请求不算普通推理。仍未投递的 agent 消息与用户原文共享 20k，
    // 且摘要必须在这些消息之前。已经移出重试请求的邮件不能再加回来。
    let pending = pending_mail(messages, dropped);
    if let Some(first) = pending {
        for (i, message) in messages.iter().enumerate().skip(first) {
            if message.context.kind == ContextKind::Agent
                && item_tokens(message) <= MAX_RETAINED_AGENT_MESSAGE_TOKENS
            {
                selected.insert(i, message.clone());
            }
        }
        let (positions, items): (Vec<_>, Vec<_>) = selected.into_iter().unzip();
        selected = select(&items, COMPACT_USER_MESSAGE_MAX_TOKENS, |_| true)
            .into_iter()
            .map(|(i, m)| (positions[i], m))
            .collect();
    }
    let summary = Message::user(if summary_text.is_empty() {
        "(no summary available)"
    } else {
        summary_text
    });
    assemble(messages, selected, Some(summary), pending)
}

/// 重置只重建初始上下文及客户端保留项，不携带旧摘要和普通会话。
pub fn reset_window_history(messages: &[Message]) -> Vec<Message> {
    reset_window_history_with_policy(messages, RetentionPolicy::default())
}

pub fn reset_window_history_with_policy(
    messages: &[Message],
    policy: RetentionPolicy,
) -> Vec<Message> {
    let selected = select(messages, RETAINED_MESSAGE_TOKEN_BUDGET, |m| {
        policy.retain_client(m)
    });
    assemble(messages, selected, None, None)
}

fn attached_notice(messages: &[Message], i: usize) -> Option<&Message> {
    let message = &messages[i];
    if !matches!(message.role, Role::User | Role::Tool) {
        return None;
    }
    messages
        .get(i + 1)
        .filter(|notice| notice.is_resize_notice())
}

/// 显式固定项不占软预算。即使预算已用完或碰到过大的结构化项，仍须扫描更早的固定项。
fn select(
    messages: &[Message],
    mut remaining: usize,
    should_retain: impl Fn(&Message) -> bool,
) -> Selected {
    let mut selected = Selected::new();
    for (i, message) in messages.iter().enumerate().rev() {
        let meta = &message.context;
        if message.is_resize_notice()
            || matches!(
                meta.kind,
                ContextKind::Prefix | ContextKind::Initial | ContextKind::Additional
            )
            || !should_retain(message)
        {
            continue;
        }
        let notice = attached_notice(messages, i);
        if meta.has_explicit_pin() {
            selected.insert(i, message.clone());
        } else if remaining > 0 {
            let notice_tokens = notice.map_or(0, |m| approx_token_count(&m.content).max(1));
            let charge_full =
                meta.is_pinned() || (meta.client_authored && meta.kind == ContextKind::Developer);
            let content_tokens =
                approx_token_count(&message.content).saturating_add(media_tokens(message));
            let structured = matches!(meta.kind, ContextKind::ToolOutput | ContextKind::Agent)
                || message.role == Role::Tool
                || !message.tool_calls.is_empty();
            let source_tokens = if charge_full || structured {
                item_tokens(message)
            } else {
                content_tokens.max(1)
            };
            let total = source_tokens.saturating_add(notice_tokens);
            if total <= remaining {
                remaining -= total;
                selected.insert(i, message.clone());
            } else if structured {
                // 工具结果不可截断或跳过后回填更早的消息。
                if meta.kind != ContextKind::Agent || meta.is_pinned() {
                    remaining = 0;
                }
                continue;
            } else {
                let available = remaining.saturating_sub(notice_tokens);
                if requires_media_boundary(message) {
                    // 媒体边界无法放下时，不得回填较旧的输入。
                    remaining = 0;
                }
                if available == 0 {
                    continue;
                }
                let overhead = source_tokens.saturating_sub(content_tokens);
                let mut limit = available.saturating_sub(overhead);
                let Some(mut truncated) = truncate(message, limit) else {
                    continue;
                };
                if charge_full && item_tokens(&truncated) > available {
                    // 固定／开发者消息的截断标记和请求包装也必须能放下。
                    limit = limit
                        .saturating_sub(item_tokens(&truncated) - available)
                        .saturating_sub(1);
                    let Some(adjusted) = truncate(&truncated, limit) else {
                        continue;
                    };
                    if item_tokens(&adjusted) > available {
                        continue;
                    }
                    truncated = adjusted;
                }
                selected.insert(i, truncated);
                remaining = 0;
            }
        } else {
            continue;
        }
        if let Some(notice) = notice {
            selected.insert(i + 1, notice.clone());
        }
    }
    // 不能在删掉中间历史后把另一次调用的同名结果接到旧调用上。
    // 先按原始相邻关系检查，最后再用 repair_tool_history 校验组内 ID。
    let mut has_call = false;
    for (i, message) in messages.iter().enumerate() {
        if message.role == Role::Tool && !message.is_standalone_tool_output() {
            if !has_call && selected.remove(&i).is_some() && attached_notice(messages, i).is_some()
            {
                selected.remove(&(i + 1));
            }
        } else if !message.is_resize_notice() {
            has_call = message.role == Role::Assistant
                && !message.tool_calls.is_empty()
                && selected.contains_key(&i);
        }
    }
    selected
}

/// 活跃输入按出现位置恢复原始内容。前缀永远置顶，初始上下文在最近真实输入之前，
/// 缺少真实输入时紧邻摘要之前；无摘要的换窗则先装载全部初始上下文。
fn assemble(
    messages: &[Message],
    mut selected: Selected,
    summary: Option<Message>,
    pending: Option<usize>,
) -> Vec<Message> {
    let mut prefix = Vec::new();
    let mut initial = Vec::new();
    let mut seen = HashSet::new();
    for (i, m) in messages.iter().enumerate().rev() {
        let kind = m.context.kind;
        if m.context.active_key().is_some_and(|key| !seen.insert(key)) {
            continue;
        }
        match kind {
            ContextKind::Prefix => prefix.push(m.clone()),
            ContextKind::Initial => initial.push(m.clone()),
            ContextKind::Additional => {
                selected.insert(i, m.clone());
            }
            _ => {}
        }
    }
    prefix.reverse();
    initial.reverse();
    let summary_position = pending.map_or(selected.len(), |first| selected.range(..first).count());
    let mut retained: Vec<_> = selected.into_values().collect();
    if let Some(summary) = summary {
        let at = retained
            .iter()
            .rposition(is_input)
            .map_or(summary_position, |index| {
                index + usize::from(index >= summary_position)
            });
        retained.insert(summary_position, summary);
        retained.splice(at..at, initial);
    } else {
        prefix.extend(initial);
    }
    prefix.extend(retained);
    // 多调用助手消息和连续结果一起提交；没有相邻调用的结果不能变成下一组同 ID 的结果。
    agent_protocol::message::repair_tool_history(&mut prefix);
    prefix
}

#[cfg(test)]
mod tests;
