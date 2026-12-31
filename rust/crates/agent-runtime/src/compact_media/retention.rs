//! Retain a suffix of a multimodal message. Harness labels and their media
//! always move together, even if the current policy charges no media tokens.

use super::audio;
use crate::token_utils::{approx_token_count, plan_token_truncation};
use agent_protocol::{MediaPart, Message};
use std::{borrow::Cow, ops::Range};

// The local retention limit covers text and file audio. The full request
// estimate accounts for images and inline audio separately.
fn retained_tokens(part: &MediaPart) -> usize {
    match part {
        MediaPart::Text { text } => approx_token_count(text),
        MediaPart::AudioFile { .. } => audio::tokens(part),
        MediaPart::Image { .. } | MediaPart::ImageFile { .. } | MediaPart::Audio { .. } => 0,
    }
}

pub(crate) fn media_tokens(m: &Message) -> usize {
    m.media
        .iter()
        .map(retained_tokens)
        .fold(0, usize::saturating_add)
}

pub(crate) fn requires_media_boundary(m: &Message) -> bool {
    m.media
        .iter()
        .any(|p| matches!(p, MediaPart::AudioFile { .. }))
}

fn opens(text: &str, media: &MediaPart) -> bool {
    let (open, named) = match media {
        MediaPart::Image { .. } | MediaPart::ImageFile { .. } => ("<image>", "<image name="),
        MediaPart::Audio { .. } | MediaPart::AudioFile { .. } => ("<audio>", "<audio name="),
        _ => return false,
    };
    text == open || (text.starts_with(named) && text.ends_with('>'))
}

fn closes(text: &str, media: &MediaPart) -> bool {
    match media {
        MediaPart::Image { .. } | MediaPart::ImageFile { .. } => text == "</image>",
        MediaPart::Audio { .. } | MediaPart::AudioFile { .. } => text == "</audio>",
        _ => false,
    }
}

pub(super) fn media_range(parts: &[MediaPart], media: usize) -> Range<usize> {
    let open = media > 0
        && matches!(&parts[media-1], MediaPart::Text { text } if opens(text, &parts[media]));
    let close =
        matches!(parts.get(media+1), Some(MediaPart::Text { text }) if closes(text, &parts[media]));
    media - usize::from(open)..media + 1 + usize::from(close)
}

/// Keep the same source indices as Codex's user_input_parts. Text typed by a
/// user that looks like a tag survives unless it labels the adjacent media.
pub(crate) fn user_text_parts(message: &Message) -> impl Iterator<Item = &str> {
    let parts = &message.media;
    let first = (!message.content.is_empty()
        && !parts.first().is_some_and(|p| opens(&message.content, p)))
    .then_some(message.content.as_str());
    first
        .into_iter()
        .chain(parts.iter().enumerate().filter_map(move |(i, part)| {
            let MediaPart::Text { text } = part else {
                return None;
            };
            if parts.get(i + 1).is_some_and(|p| opens(text, p))
                || (i > 0 && closes(text, &parts[i - 1]))
            {
                return None;
            }
            Some(text.as_str())
        }))
}

/// Match UserMessageItem::message(), joining text fragments without separators.
pub(crate) fn text_content(message: &Message) -> Cow<'_, str> {
    let mut parts = user_text_parts(message);
    let mut text = Cow::Borrowed(parts.next().unwrap_or_default());
    for fragment in parts {
        text.to_mut().push_str(fragment);
    }
    text
}

pub(super) fn remove_clip(message: &mut Message, part: usize) {
    if part == 0 && opens(&message.content, &message.media[part]) {
        message.content.clear();
    }
    message.media.drain(media_range(&message.media, part));
}

pub(crate) fn truncate_message(mut m: Message, mut remaining: usize) -> Option<Message> {
    let has_prefix = !m.content.is_empty();
    if has_prefix {
        m.media
            .insert(0, MediaPart::text(std::mem::take(&mut m.content)));
    }
    let mut start = m.media.len();
    while remaining > 0 && start > 0 {
        let last = start - 1;
        let media = match &m.media[last] {
            MediaPart::Text { text } if last > 0 && closes(text, &m.media[last - 1]) => last - 1,
            MediaPart::Text { text } => {
                let cost = approx_token_count(text);
                if let Some(plan) = plan_token_truncation(text, remaining) {
                    m.media[last] = MediaPart::text(plan.apply(text));
                }
                remaining = remaining.saturating_sub(cost);
                start = last;
                continue;
            }
            _ => last,
        };
        let range = media_range(&m.media[..start], media);
        let tokens = m.media[range.clone()]
            .iter()
            .map(retained_tokens)
            .fold(0, usize::saturating_add);
        if tokens > remaining {
            break;
        }
        remaining -= tokens;
        start = range.start;
    }
    if has_prefix && start == 0 {
        if let MediaPart::Text { text } = m.media.remove(0) {
            m.content = text;
        }
    } else {
        m.media.drain(..start);
    }
    m.media
        .retain(|p| !matches!(p, MediaPart::Text { text } if text.is_empty()));
    m.context.incomplete = true;
    (!m.media.is_empty() || !m.content.is_empty()).then_some(m)
}
