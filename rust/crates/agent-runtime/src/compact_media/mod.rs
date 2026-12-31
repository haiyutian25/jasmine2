//! Media projection and budgeting for inference, retained history and summaries.
//! Derived from OpenAI Codex context and media budgeting
//! (Apache-2.0). The Android history stores transcripts directly on each clip.

mod audio;
mod budget;
mod retention;
#[cfg(test)]
mod tests;

pub(crate) use budget::{confirm_files, omit_file, rejected_file};
pub use budget::{discard_rejected_inline, retry_audio, trim_audio};
pub(crate) use retention::{
    media_tokens, requires_media_boundary, text_content, truncate_message, user_text_parts,
};

use crate::token_utils::approx_bytes_for_tokens;
use agent_protocol::{MediaPart, Message};
use base64::{Engine, engine::general_purpose::STANDARD};
use sha2::{Digest, Sha256};
use std::collections::VecDeque;
use std::sync::Mutex;

const RESIZED_IMAGE_BYTES: usize = 7373;
const MAX_PATCHES: usize = 10_000;

// Keep only bounded measurements and digests, never the media itself. Don't
// hold a lock across parsing, which can take time for longer recordings.
struct ProbeCache<T>(Mutex<VecDeque<([u8; 32], T)>>);

impl<T: Copy> ProbeCache<T> {
    const fn new() -> Self {
        Self(Mutex::new(VecDeque::new()))
    }

    fn get(&self, url: &str, capacity: usize, measure: impl FnOnce() -> T) -> T {
        let key: [u8; 32] = Sha256::digest(url.as_bytes()).into();
        if let Ok(cache) = self.0.lock() {
            if let Some((_, value)) = cache.iter().find(|(k, _)| k == &key) {
                return *value;
            }
        }
        let value = measure();
        if let Ok(mut cache) = self.0.lock() {
            if cache.len() == capacity {
                cache.pop_front();
            }
            cache.push_back((key, value));
        }
        value
    }
}

fn patches(width: usize, height: usize) -> usize {
    width
        .div_ceil(32)
        .saturating_mul(height.div_ceil(32))
        .min(MAX_PATCHES)
}

fn inline_image_bytes(url: &str) -> Option<usize> {
    static CACHE: ProbeCache<Option<usize>> = ProbeCache::new();
    CACHE.get(url, 32, || {
        let (header, payload) = url.split_once(',')?;
        if !header.get(..11)?.eq_ignore_ascii_case("data:image/")
            || !header.split(';').any(|p| p.eq_ignore_ascii_case("base64"))
        {
            return None;
        }
        let data = STANDARD.decode(payload).ok()?;
        let size = imagesize::blob_size(&data).ok()?;
        Some(approx_bytes_for_tokens(patches(size.width, size.height)))
    })
}

fn part_bytes(part: &MediaPart) -> usize {
    match part {
        MediaPart::Text { text } => text.len(),
        MediaPart::Image {
            detail, image_url, ..
        } if detail.as_deref() == Some("original") => {
            inline_image_bytes(image_url).unwrap_or(RESIZED_IMAGE_BYTES)
        }
        MediaPart::ImageFile {
            detail,
            width,
            height,
            ..
        } if detail.as_deref() == Some("original") => {
            let cost = match (*width, *height) {
                (Some(w), Some(h)) if w > 0 && h > 0 => patches(w as usize, h as usize),
                _ => MAX_PATCHES,
            };
            approx_bytes_for_tokens(cost)
        }
        MediaPart::Image { .. } | MediaPart::ImageFile { .. } => RESIZED_IMAGE_BYTES,
        MediaPart::Audio { .. } | MediaPart::AudioFile { .. } => {
            approx_bytes_for_tokens(audio::tokens(part))
        }
    }
}

pub(crate) fn estimate_media_bytes(message: &Message) -> usize {
    message
        .media
        .iter()
        .map(part_bytes)
        .fold(0, usize::saturating_add)
}

/// Apply only to the request projection. Switching to a text model must not
/// permanently discard the attachment or send a private transcript in its place.
pub fn project(messages: &mut [Message], supports_images: bool, supports_audio: bool) {
    if supports_images && supports_audio {
        return;
    }
    for part in messages.iter_mut().flat_map(|m| &mut m.media) {
        let text = match part {
            MediaPart::Image { .. } | MediaPart::ImageFile { .. } if !supports_images => {
                "image content omitted because you do not support image input"
            }
            MediaPart::Audio { .. } | MediaPart::AudioFile { .. } if !supports_audio => {
                "audio content omitted because you do not support audio input"
            }
            _ => continue,
        };
        *part = MediaPart::text(text);
    }
}
