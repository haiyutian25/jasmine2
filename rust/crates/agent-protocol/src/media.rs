//! Stored attachment references. Provider adapters project only the fields
//! accepted by that protocol. Dimensions, durations and transcripts stay local.

use serde::{Deserialize, Serialize};

#[derive(Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum MediaPart {
    /// A text fragment following another part, including harness media labels.
    Text { text: String },
    Image {
        image_url: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        detail: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        width: Option<u32>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        height: Option<u32>,
    },
    ImageFile {
        file_id: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        detail: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        width: Option<u32>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        height: Option<u32>,
    },
    Audio {
        audio_url: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        duration_ms: Option<u64>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        transcript: Option<String>,
    },
    AudioFile {
        file_id: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        duration_ms: Option<u64>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        transcript: Option<String>,
    },
}

// URLs can contain private query parameters or entire recordings. Keep them,
// file handles and transcripts out of assertion failures and debug logging.
impl std::fmt::Debug for MediaPart {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let kind = match self {
            Self::Text { .. } => "Text",
            Self::Image { .. } => "Image",
            Self::ImageFile { .. } => "ImageFile",
            Self::Audio { .. } => "Audio",
            Self::AudioFile { .. } => "AudioFile",
        };
        f.debug_struct(kind).finish_non_exhaustive()
    }
}

impl MediaPart {
    pub fn text(text: impl Into<String>) -> Self {
        Self::Text { text: text.into() }
    }

    pub fn image(url: impl Into<String>) -> Self {
        Self::Image {
            image_url: url.into(),
            detail: None,
            width: None,
            height: None,
        }
    }

    pub fn audio(url: impl Into<String>) -> Self {
        Self::Audio {
            audio_url: url.into(),
            duration_ms: None,
            transcript: None,
        }
    }

    pub fn audio_file(id: impl Into<String>) -> Self {
        Self::AudioFile {
            file_id: id.into(),
            duration_ms: None,
            transcript: None,
        }
    }

    pub fn is_audio(&self) -> bool {
        matches!(self, Self::Audio { .. } | Self::AudioFile { .. })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{ContextMetadata, Message};

    #[test]
    fn debug_output_omits_media_contents_and_identifiers() {
        let media = [
            MediaPart::text("private text"),
            MediaPart::image("private image"),
            MediaPart::audio("private recording"),
            MediaPart::AudioFile {
                file_id: "private handle".into(),
                duration_ms: None,
                transcript: Some("private transcript".into()),
            },
        ];
        let debug = format!("{media:?}");
        assert!(!debug.contains("private"));
        assert!(debug.contains("AudioFile"));
    }

    #[test]
    fn old_text_only_records_and_attachment_occurrences_round_trip() {
        let legacy = serde_json::json!({
            "role":"user", "content":"hi", "timestamp_ms":2,
            "tool_calls":[], "tool_call_id":null
        });
        let mut message: Message = serde_json::from_value(legacy.clone()).unwrap();
        assert_eq!(serde_json::to_value(&message).unwrap(), legacy);
        message.context = ContextMetadata::pinned();
        message.media = vec![
            MediaPart::image("https://example.com/i.png"),
            MediaPart::audio_file("file-a"),
            MediaPart::AudioFile {
                file_id: "file-a".into(),
                duration_ms: Some(1021),
                transcript: Some("second occurrence".into()),
            },
        ];
        let bytes = serde_json::to_vec(&message).unwrap();
        assert_eq!(serde_json::from_slice::<Message>(&bytes).unwrap(), message);
    }
}
