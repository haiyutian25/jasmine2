use super::*;
use crate::compact::format_summary_text;
use agent_protocol::{MediaPart, ToolCall};

fn typed(mut message: Message, kind: ContextKind, key: &str) -> Message {
    message.context.kind = kind;
    message.context.key = Some(key.to_owned());
    message
}

fn pinned(mut message: Message) -> Message {
    message.context.retain_across_windows = Some(true);
    message.context.retain_in_children = Some(false);
    message
}

fn contents(messages: &[Message]) -> Vec<&str> {
    messages.iter().map(|m| m.content.as_str()).collect()
}

#[test]
fn repeated_compaction_keeps_only_current_context_and_latest_summary() {
    let prefix = typed(Message::system("prefix"), ContextKind::Prefix, "cwd");
    let initial = typed(Message::system("initial"), ContextKind::Initial, "cwd");
    let current = typed(Message::system("current"), ContextKind::Additional, "cwd");
    let pin = pinned(Message::user("pin"));
    let first = build_compacted_history(
        &[
            prefix.clone(),
            typed(Message::system("old"), ContextKind::Initial, "cwd"),
            typed(Message::system("previous"), ContextKind::Additional, "cwd"),
            pin.clone(),
            Message::user("first"),
            Message::assistant("answer"),
        ],
        &format_summary_text("first handoff"),
    );
    let mut updated = first;
    updated.extend([initial.clone(), current.clone(), Message::user("second")]);
    let handoff = format_summary_text("replacement");
    let local = build_compacted_history(&updated, &handoff);
    assert_eq!(
        contents(&local),
        [
            "prefix", "pin", "first", "current", "initial", "second", &handoff
        ]
    );
    let reset = reset_window_history(&local);
    assert_eq!(reset, [prefix, initial, pin, current]);
    assert_eq!(reset_window_history(&reset), reset);
}

#[test]
fn explicit_pins_are_free_and_occurrences_keep_their_order() {
    let instruction = pinned(typed(
        Message::system("x".repeat(RETAINED_MESSAGE_TOKEN_BUDGET * 4 + 1)),
        ContextKind::Developer,
        "policy",
    ));
    let mut pinned_user = pinned(Message::user("same"));
    pinned_user.media.push(MediaPart::audio_file("clip"));
    let ordinary = Message::user("same");
    let history = [
        ordinary.clone(),
        instruction.clone(),
        pinned_user.clone(),
        ordinary.clone(),
    ];
    let compacted = build_compacted_history(&history, "summary");
    assert_eq!(&compacted[..4], &history);
    let selected = select(&history, 0, |_| true);
    assert_eq!(
        selected.into_values().collect::<Vec<_>>(),
        [instruction, pinned_user]
    );
}

#[test]
fn reset_respects_client_defaults_overrides_and_legacy_budget() {
    let mut developer = typed(
        Message::system("developer"),
        ContextKind::Developer,
        "client",
    );
    developer.context.client_authored = true;
    let output = Message::standalone_tool_output("plan", "client output");
    let mut excluded = Message::standalone_tool_output("user", "drop");
    excluded.context.retain_across_windows = Some(false);
    let mut legacy = developer.clone();
    legacy.context.retain_across_windows = Some(true);
    legacy.content = "legacy".into();
    let history = [
        legacy.clone(),
        developer,
        output,
        excluded,
        Message::user(format_summary_text("previous")),
        Message::assistant("answer"),
        pinned(Message::user("pin")),
    ];
    assert_eq!(
        contents(&reset_window_history(&history)),
        ["legacy", "client output", "pin"]
    );
    let policy = RetentionPolicy {
        retain_client_tool_outputs: false,
        retain_client_developer_messages: true,
    };
    assert_eq!(
        contents(&reset_window_history_with_policy(&history, policy)),
        ["legacy", "developer", "pin"]
    );
    assert_eq!(
        contents(&build_compacted_history(&history, "next")),
        ["legacy", "pin", "next"]
    );
    assert!(select(&[legacy], 0, |_| true).is_empty());
}

#[test]
fn oversized_named_output_blocks_backfill_but_not_an_earlier_pin() {
    let history = [
        pinned(Message::user("pin")),
        Message::standalone_tool_output("older", "old"),
        Message::standalone_tool_output("plan", "x".repeat(RETAINED_MESSAGE_TOKEN_BUDGET * 4 + 1)),
        Message::user("new"),
    ];
    let retained = reset_window_history(&history);
    assert_eq!(contents(&retained), ["pin"]);
}

#[test]
fn generated_resize_notices_follow_only_their_source() {
    let generated = typed(
        Message::system("<image_resize_notice>reduced</image_resize_notice>"),
        ContextKind::Developer,
        "resize",
    );
    let mut authored = generated.clone();
    authored.context.client_authored = true;
    let history = [
        Message::tool_result("call", "ordinary tool"),
        generated.clone(),
        pinned(Message::user("first")),
        authored,
        pinned(Message::user("second")),
        generated.clone(),
    ];
    let result = reset_window_history(&history);
    assert_eq!(contents(&result), ["first", "second", &generated.content]);
    assert!(!result[2].context.client_authored);
}

#[test]
fn pinned_tool_exchanges_require_paired_ids_from_the_same_group() {
    let call = || {
        pinned(Message::assistant_with_tool_calls(
            "",
            vec![ToolCall {
                id: "same".into(),
                name: "search".into(),
                arguments: "{}".into(),
            }],
        ))
    };
    let valid = [
        call(),
        pinned(Message::tool_result("same", "ok")),
        typed(
            Message::system("reduced"),
            ContextKind::ResizeNotice,
            "resize",
        ),
    ];
    let mut history = vec![
        call(),
        Message::tool_result("same", "skip"),
        Message::assistant("separator"),
        pinned(Message::tool_result("same", "wrong")),
    ];
    history.extend_from_slice(&valid);
    assert_eq!(reset_window_history(&history), valid);
}

#[test]
fn local_text_keeps_unicode_parts_without_media_transcripts_or_wrapper_labels() {
    let mut user = Message::user("开头");
    user.media = vec![
        MediaPart::text("<audio>"),
        MediaPart::AudioFile {
            file_id: "clip".into(),
            duration_ms: None,
            transcript: Some("private".into()),
        },
        MediaPart::text("</audio>"),
        MediaPart::text("文".repeat(COMPACT_USER_MESSAGE_MAX_TOKENS * 2)),
        MediaPart::text("结尾"),
    ];
    let retained = build_compacted_history(&[user], "next");
    assert!(retained[0].context.incomplete);
    let text = text_content(&retained[0]);
    assert!(text.starts_with("开头") && text.ends_with("结尾"));
    assert_eq!(text.matches("tokens truncated").count(), 1);
    assert!(!text.contains("audio"));
    assert!(
        retained[0]
            .media
            .iter()
            .all(|part| matches!(part, MediaPart::Text { .. }))
    );
}

#[test]
fn legacy_fragments_and_visible_hooks_are_distinct_from_user_input() {
    let hook = r#"<hook_prompt hook_run_id="run">instructions</hook_prompt>"#;
    let mut mixed = Message::user("other");
    mixed.media.push(MediaPart::text(hook));
    let history = [
        Message::user("# AGENTS.md instructions for project\n<INSTRUCTIONS>text</INSTRUCTIONS>"),
        Message::user("<ENVIRONMENT_CONTEXT>old</environment_context>"),
        Message::user("<skill>helper</skill>"),
        Message::user("<external_data>read</external_data>"),
        Message::user("<codex_internal_context source=\"state\">hidden</codex_internal_context>"),
        Message::user(
            "Warning: The maximum number of unified exec processes you can keep open is 60",
        ),
        mixed,
        Message::user(hook),
        Message::user("<environment_context>partial"),
        Message::user("question"),
    ];
    assert_eq!(
        contents(&build_compacted_history(&history, "summary")),
        ["<environment_context>partial", "question", "summary"]
    );
}

#[test]
fn latest_active_context_is_restored_at_original_position_and_prefix_goes_first() {
    let history = [
        typed(Message::system("old"), ContextKind::Additional, "workspace"),
        Message::user("first"),
        typed(
            Message::system("current"),
            ContextKind::Additional,
            "workspace",
        ),
        typed(Message::system("initial"), ContextKind::Initial, "cwd"),
        Message::user("second"),
        typed(Message::system("prefix"), ContextKind::Prefix, "base"),
        Message::assistant("answer"),
    ];
    assert_eq!(
        contents(&build_compacted_history(&history, "summary")),
        ["prefix", "first", "current", "initial", "second", "summary"]
    );
    assert_eq!(
        contents(&reset_window_history(&history)),
        ["prefix", "initial", "current"]
    );
}

#[test]
fn undelivered_agent_mail_is_kept_once_after_the_summary_and_retry_cutoff() {
    let mut mail = typed(
        Message::user("Message Type: FINAL_ANSWER\nDone"),
        ContextKind::Agent,
        "child",
    );
    mail.context.pending = true;
    let history = [
        Message::user("before"),
        mail.clone(),
        Message::user("after"),
        Message::assistant("answer"),
    ];
    let result = build_compacted_history(&history, "handoff");
    assert_eq!(
        contents(&result),
        ["before", "handoff", &mail.content, "after"]
    );
    assert!(result[2].context.pending);
    assert_eq!(
        contents(&build_compacted_history_after_retry(&history, "handoff", 2)),
        ["before", "after", "handoff"]
    );
}
