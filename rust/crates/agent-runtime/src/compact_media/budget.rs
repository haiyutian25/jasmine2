//! Responses hydrates a request to 24 kHz mono PCM16. A recording is an
//! occurrence, not an ID: repeated file IDs and transcripts stay independent.

use super::{audio, retention::remove_clip};
use agent_protocol::context::AudioRoute;
use agent_protocol::error::AudioInputErrorKind;
use agent_protocol::{MediaPart, Message, ProviderError, Role};
use std::collections::BTreeMap;

const MAX_HYDRATED_AUDIO_BYTES: u64 = 64 * 1024 * 1024;
const MAX_AUDIO_RETRIES: usize = 3;
type Edits = BTreeMap<usize, Vec<usize>>;

/// Each edit lists parts in descending order, before any indices have changed.
fn apply_edits(messages: &mut Vec<Message>, edits: Edits) -> bool {
    if edits.is_empty() {
        return false;
    }
    let mut next = 0;
    messages.retain_mut(|message| {
        let index = next;
        next += 1;
        let Some(parts) = edits.get(&index) else {
            return true;
        };
        for &part in parts {
            if message.role == Role::Tool {
                message.media.remove(part);
            } else {
                remove_clip(message, part);
            }
        }
        message.context.incomplete = true;
        if message.media.is_empty() && message.content.is_empty() {
            if message.role == Role::Tool {
                message.content = "[Audio omitted to fit the combined audio limit.]".into();
            } else if message.tool_calls.is_empty() {
                return false;
            }
        }
        true
    });
    true
}

/// Reserve the current input and unsampled tool outputs, then keep the newest
/// historical clips that fit. A single recording is validated by the provider.
/// For compaction's private prompt pass usize::MAX to reserve no suffix.
pub fn trim_audio(messages: &mut Vec<Message>, protected_from: usize) -> bool {
    let edits = excess_audio(messages, protected_from);
    apply_edits(messages, edits)
}

fn excess_audio(messages: &[Message], protected_from: usize) -> Edits {
    let mut remaining = MAX_HYDRATED_AUDIO_BYTES;
    let mut edits = Edits::new();
    for (index, message) in messages.iter().enumerate().rev() {
        for (j, part) in message.media.iter().enumerate().rev() {
            if !part.is_audio() {
                continue;
            }
            let cost = audio::pcm_bytes(part);
            if index >= protected_from || remaining == MAX_HYDRATED_AUDIO_BYTES || cost <= remaining
            {
                remaining = remaining.saturating_sub(cost);
            } else {
                edits.entry(index).or_default().push(j);
            }
        }
    }
    edits
}

fn submitted_clips(messages: &[Message]) -> impl Iterator<Item = (usize, usize, &MediaPart)> {
    messages.iter().enumerate().flat_map(|(index, message)| {
        message
            .media
            .iter()
            .enumerate()
            .filter(|(_, part)| audio::submitted(part))
            .map(move |(part, media)| (index, part, media))
    })
}

/// Retire an unambiguously rejected, unsampled inline recording from history.
/// The caller persists this repair and still returns the original error.
pub fn discard_rejected_inline(
    error: &ProviderError,
    messages: &mut Vec<Message>,
    unsampled_from: usize,
) -> bool {
    if !error.is_rejected_recording() {
        return false;
    }
    let too_long = matches!(
        error,
        ProviderError::InvalidAudioInput {
            kind: AudioInputErrorKind::RecordingTooLong,
            ..
        }
    );
    let rejected = {
        let mut clips = submitted_clips(messages).peekable();
        let Some(first) = clips.next() else {
            return false;
        };
        if clips.peek().is_none() {
            first
        } else if too_long {
            let mut overlong = std::iter::once(first)
                .chain(clips)
                .filter(|(_, _, part)| audio::exceeds_recording_limit(part));
            let Some(candidate) = overlong.next() else {
                return false;
            };
            if overlong.next().is_some() {
                return false;
            }
            candidate
        } else {
            return false;
        }
    };
    let (index, part, media) = rejected;
    if index < unsampled_from || !matches!(media, MediaPart::Audio { .. }) {
        return false;
    }
    apply_edits(messages, BTreeMap::from([(index, vec![part])]))
}

/// Only an explicit aggregate rejection can advance the window by one clip.
/// Do not retry a lone recording or displace audio required in this turn.
pub fn retry_audio(
    error: &ProviderError,
    retries: &mut usize,
    messages: &mut Vec<Message>,
    protected_from: usize,
) -> bool {
    if !error.is_combined_audio_limit() || *retries >= MAX_AUDIO_RETRIES {
        return false;
    }
    let (index, part) = {
        let mut clips = submitted_clips(messages);
        let Some((index, part, _)) = clips.next() else {
            return false;
        };
        if index >= protected_from || clips.next().is_none() {
            return false;
        }
        (index, part)
    };
    *retries += 1;
    apply_edits(messages, BTreeMap::from([(index, vec![part])]))
}

/// Attribute a rejection against the actual projection, before changing history.
pub(crate) fn rejected_file<'a>(
    error: &ProviderError,
    messages: &'a [Message],
    route: Option<&AudioRoute>,
) -> Option<&'a str> {
    let unknown_file = error.is_unknown_file();
    if !unknown_file && !error.is_rejected_recording() {
        return None;
    }
    let mut files = Vec::new();
    let mut confirmed = std::collections::HashSet::new();
    for message in messages {
        for media in &message.media {
            match media {
                MediaPart::AudioFile { file_id, .. } => {
                    if message.role == Role::Tool {
                        return None;
                    }
                    files.push(file_id.as_str());
                    if route.is_some() && message.context.accepted_audio_on.as_ref() == route {
                        confirmed.insert(file_id.as_str());
                    }
                }
                MediaPart::Audio { .. } if !unknown_file && audio::submitted(media) => return None,
                MediaPart::ImageFile { .. } if unknown_file => return None,
                _ => {}
            }
        }
    }
    if files.len() == 1 {
        return files.first().copied();
    }
    // A formerly accepted file can expire. Only a recording-specific error
    // can distinguish the one new upload from other, already decoded files.
    if unknown_file {
        return None;
    }
    let mut unseen = files.into_iter().filter(|id| !confirmed.contains(id));
    let first = unseen.next()?;
    unseen.next().is_none().then_some(first)
}

pub(crate) fn confirm_files(messages: &mut [Message], route: &AudioRoute) -> bool {
    let mut changed = false;
    for message in messages {
        if message.role != Role::Tool
            && message.context.accepted_audio_on.as_ref() != Some(route)
            && message
                .media
                .iter()
                .any(|p| matches!(p, MediaPart::AudioFile { .. }))
        {
            message.context.accepted_audio_on = Some(route.clone());
            changed = true;
        }
    }
    changed
}

pub(crate) fn omit_file(messages: &mut Vec<Message>, rejected: &str) {
    messages.retain_mut(|message| {
        if message.role == Role::Tool {
            return true;
        }
        let before = message.media.len();
        message.media.retain(
            |part| !matches!(part, MediaPart::AudioFile { file_id, .. } if file_id == rejected),
        );
        if before == message.media.len() {
            return true;
        }
        message.context.incomplete = true;
        message.role != Role::User || !message.content.is_empty() || !message.media.is_empty()
    });
}
