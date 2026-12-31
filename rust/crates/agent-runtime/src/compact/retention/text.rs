use crate::compact_media::{requires_media_boundary, truncate_message, user_text_parts};
use crate::token_utils::{TextTruncation, approx_token_count, plan_token_truncation};
use agent_protocol::{MediaPart, Message};

/// Apply the local head/tail cut to concatenated user text while keeping each
/// original text fragment separate. Never copy discarded media or transcripts.
pub(super) fn local_text(
    message: &Message,
    plan: Option<TextTruncation>,
) -> (String, Vec<MediaPart>) {
    if message.media.is_empty() {
        let text = match plan {
            Some(cut) => cut.apply(&message.content),
            None => message.content.clone(),
        };
        return (text, Vec::new());
    }
    let mut parts = Vec::new();
    let mut offset = 0;
    for text in user_text_parts(message) {
        let start = offset;
        offset += text.len();
        let Some(cut) = &plan else {
            parts.push(text.to_owned());
            continue;
        };
        if offset <= cut.removed.start || start >= cut.removed.end {
            parts.push(text.to_owned());
            continue;
        }
        if start < cut.removed.start {
            parts.push(text[..cut.removed.start - start].to_owned());
        }
        if start <= cut.removed.start {
            parts.push(cut.marker.clone());
        }
        if offset > cut.removed.end {
            parts.push(text[cut.removed.end - start..].to_owned());
        }
    }
    let mut parts = parts.into_iter();
    let first = parts.next().unwrap_or_default();
    (first, parts.map(MediaPart::text).collect())
}

/// Only charged media uses newest-first boundary truncation. Without it Codex
/// spends the text budget from the front, preserving even trailing free media.
pub(super) fn truncate(message: &Message, mut remaining: usize) -> Option<Message> {
    if requires_media_boundary(message) {
        return truncate_message(message.clone(), remaining);
    }
    let mut result = message.clone();
    let mut take_text = |text: &mut String| {
        if remaining == 0 {
            text.clear();
            return;
        }
        let cost = approx_token_count(text);
        if let Some(cut) = plan_token_truncation(text, remaining) {
            *text = cut.apply(text);
        }
        remaining = remaining.saturating_sub(cost);
    };
    take_text(&mut result.content);
    result.media.retain_mut(|part| match part {
        MediaPart::Text { text } => {
            take_text(text);
            !text.is_empty()
        }
        _ => true,
    });
    result.context.incomplete = true;
    (!result.content.is_empty() || !result.media.is_empty()).then_some(result)
}
