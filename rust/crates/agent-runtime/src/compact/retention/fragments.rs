//! 兼容未写入来源元数据的旧历史。只有完整标记才识别为上下文，
//! 不依据用户正文授予开发者权限或固定保留资格。

use super::is_summary_message;
use agent_protocol::context::ContextKind;
use agent_protocol::{MediaPart, Message, Role};

fn marked(text: &str, start: &str, end: &str) -> bool {
    text.get(..start.len())
        .is_some_and(|s| s.eq_ignore_ascii_case(start))
        && text
            .get(text.len().saturating_sub(end.len())..)
            .is_some_and(|s| s.eq_ignore_ascii_case(end))
}

fn hook_fragment(text: &str) -> bool {
    let Some(attrs) = text.trim().strip_prefix("<hook_prompt") else {
        return false;
    };
    if !attrs.starts_with(char::is_whitespace) {
        return false;
    }
    let Some(value) = attrs
        .trim_start()
        .strip_prefix("hook_run_id")
        .and_then(|s| s.trim_start().strip_prefix('='))
        .map(str::trim_start)
    else {
        return false;
    };
    let Some(quote @ ('\'' | '"')) = value.chars().next() else {
        return false;
    };
    value[1..].split_once(quote).is_some_and(|(id, body)| {
        let body = body.trim_start();
        !id.trim().is_empty()
            && (body == "/>" || (body.starts_with('>') && body.ends_with("</hook_prompt>")))
    })
}

fn is_user_message(m: &Message) -> bool {
    let contextual = |text: &str| hook_fragment(text) || is_contextual(text.trim());
    m.role == Role::User
        && m.context.kind == ContextKind::Ordinary
        && !contextual(&m.content)
        && !m
            .media
            .iter()
            .any(|part| matches!(part, MediaPart::Text {text} if contextual(text)))
}

pub(super) fn is_real_user(m: &Message) -> bool {
    is_user_message(m) && !is_summary_message(&crate::compact_media::text_content(m))
}

fn is_contextual(text: &str) -> bool {
    const MARKERS: &[(&str, &str)] = &[
        ("# AGENTS.md instructions", "</INSTRUCTIONS>"),
        ("<environment_context>", "</environment_context>"),
        (
            "<agent_message_board_notification>",
            "</agent_message_board_notification>",
        ),
        ("<skill>", "</skill>"),
        ("<user_shell_command>", "</user_shell_command>"),
        ("<turn_aborted>", "</turn_aborted>"),
        ("<subagent_notification>", "</subagent_notification>"),
        ("<recommended_plugins>", "</recommended_plugins>"),
    ];
    MARKERS.iter().any(|&(start, end)| marked(text, start, end))
        || text
            .strip_prefix("<external_")
            .and_then(|rest| rest.split_once('>'))
            .is_some_and(|(key, body)| body.ends_with(&format!("</external_{key}>")))
        || (text.starts_with("<goal_context>") && text.ends_with("</goal_context>"))
        || text
            .strip_prefix("<codex_internal_context source=\"")
            .and_then(|rest| rest.split_once("\">"))
            .is_some_and(|(source, body)| {
                source.starts_with(|c: char| c.is_ascii_lowercase())
                    && source
                        .bytes()
                        .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'_')
                    && body.ends_with("</codex_internal_context>")
            })
        || text.starts_with(
            "Warning: The maximum number of unified exec processes you can keep open is",
        )
        || (text.starts_with("Warning: apply_patch was requested via ")
            && text.ends_with("Use the apply_patch tool instead of exec_command."))
        || text.starts_with(
            "Warning: Your account was flagged for potentially high-risk cyber activity",
        )
}
