//! Host-owned history annotations. They never change a message's wire role.

use crate::Message;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};

/// The source of an input, separate from the role accepted by a provider.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ContextKind {
    #[default]
    Ordinary,
    Developer,
    /// A standalone output supplied by the client, without a model tool call.
    ToolOutput,
    /// A live input such as an attached workspace or an environment entry.
    Additional,
    /// Reinsert before the latest real input on compaction.
    Initial,
    /// Reinsert ahead of all retained history.
    Prefix,
    Agent,
    Hook,
    ResizeNotice,
}

/// File audio in this message was accepted by regular inference on this route.
#[derive(Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct AudioRoute {
    pub model: String,
    pub scope: String,
}

impl std::fmt::Debug for AudioRoute {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AudioRoute").finish_non_exhaustive()
    }
}

#[derive(Debug, Default, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(default)]
pub struct ContextMetadata {
    pub kind: ContextKind,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub retain_across_windows: Option<bool>,
    /// Distinguishes an explicit client pin from legacy feature-based retention.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub retain_in_children: Option<bool>,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub client_authored: bool,
    /// For additional, initial and prefix context, the newest value for a key wins.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub key: Option<String>,
    /// An agent delivery unseen by regular inference. Summarizing does not deliver it.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub pending: bool,
    /// Truncated text is not proof of complete delivery.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub incomplete: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub accepted_audio_on: Option<AudioRoute>,
}

impl ContextMetadata {
    pub fn is_default(&self) -> bool {
        self == &Self::default()
    }

    pub fn pinned() -> Self {
        Self {
            retain_across_windows: Some(true),
            retain_in_children: Some(true),
            ..Self::default()
        }
    }

    pub fn is_pinned(&self) -> bool {
        self.retain_across_windows == Some(true)
    }

    pub fn has_explicit_pin(&self) -> bool {
        self.is_pinned()
            && (self.retain_in_children.is_some()
                || !matches!(self.kind, ContextKind::Developer | ContextKind::ToolOutput))
    }

    /// Only live context entries replace an earlier value. A tool name or
    /// agent identifier can legitimately occur many times in a conversation.
    pub fn active_key(&self) -> Option<(ContextKind, &str)> {
        match self.kind {
            ContextKind::Prefix | ContextKind::Initial | ContextKind::Additional => self
                .key
                .as_deref()
                .filter(|key| !key.trim().is_empty())
                .map(|key| (self.kind, key)),
            _ => None,
        }
    }
}

/// Emit only changes to keyed live context in the pending suffix. The saved
/// prefix must stay byte-for-byte intact until a window replacement commits.
/// Return the length of the pending suffix after deduplication.
pub fn deduplicate_active_context(messages: &mut Vec<Message>, protected: usize) -> usize {
    let boundary = messages.len().saturating_sub(protected);
    let (history, input) = messages.split_at(boundary);
    if !input.iter().any(|m| m.context.active_key().is_some()) {
        return input.len();
    }
    let mut latest = HashMap::new();
    let mut removed = HashSet::new();
    for (i, message) in input.iter().enumerate() {
        let Some(key) = message.context.active_key() else {
            continue;
        };
        if let Some(previous) = latest.insert(key, i) {
            removed.insert(previous);
        }
    }
    for old in history.iter().rev() {
        if latest.is_empty() {
            break;
        }
        let Some(i) = old.context.active_key().and_then(|key| latest.remove(&key)) else {
            continue;
        };
        let message = &input[i];
        if old.role == message.role
            && old.context == message.context
            && old.content == message.content
            && old.media == message.media
        {
            removed.insert(i);
        }
    }
    let pending = input.len() - removed.len();
    if !removed.is_empty() {
        let mut index = 0;
        messages.retain(|_| {
            let keep = index < boundary || !removed.contains(&(index - boundary));
            index += 1;
            keep
        });
    }
    pending
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keyed_updates_preserve_unchanged_positions_and_pending_input_boundary() {
        let entry = |kind, text: &str| {
            let mut message = Message::system(text);
            message.context.kind = kind;
            message.context.key = Some("workspace".into());
            message
        };
        let mut prefix = entry(ContextKind::Prefix, "prefix");
        prefix.timestamp_ms = 1;
        let mut messages = vec![
            prefix.clone(),
            entry(ContextKind::Additional, "old"),
            Message::user("previous"),
            entry(ContextKind::Prefix, "prefix"),
            entry(ContextKind::Additional, "interim"),
            entry(ContextKind::Additional, "latest"),
            Message::standalone_tool_output("workspace", "one"),
            Message::standalone_tool_output("workspace", "two"),
            Message::user("new"),
        ];
        assert_eq!(deduplicate_active_context(&mut messages, 6), 4);
        assert_eq!(messages[0], prefix);
        assert_eq!(
            messages
                .iter()
                .map(|m| m.content.as_str())
                .collect::<Vec<_>>(),
            ["prefix", "old", "previous", "latest", "one", "two", "new"]
        );
        assert_eq!(deduplicate_active_context(&mut messages, 4), 4);
    }
}
