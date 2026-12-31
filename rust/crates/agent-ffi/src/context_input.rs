//! Only the runtime can supply tool call identifiers.
use super::{AgentFfiError, RuntimeConfig};
use agent_protocol::{ContextKind, ContextMetadata, MediaPart, Message, Role};
use serde::Deserialize;

#[derive(Default, Deserialize)]
#[serde(default, deny_unknown_fields, rename_all = "camelCase")]
pub(super) struct ContextInput {
    media: Vec<MediaPart>,
    pin_input: bool,
    context: Vec<Entry>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct Entry {
    kind: ContextKind,
    content: String,
    key: Option<String>,
    retain_across_windows: Option<bool>,
    retain_in_children: Option<bool>,
    #[serde(default)]
    pending: bool,
    #[serde(default)]
    media: Vec<MediaPart>,
}

fn invalid() -> AgentFfiError {
    AgentFfiError::Session {
        code: "E_CONTEXT_INPUT".into(),
        detail: "无效的附件或上下文配置".into(),
    }
}

impl ContextInput {
    pub(super) fn parse(json: &str) -> Result<Self, AgentFfiError> {
        serde_json::from_str(json).map_err(|_| invalid())
    }

    pub(super) fn apply(self, config: &mut RuntimeConfig) -> Result<(), AgentFfiError> {
        config.input_media = self.media;
        config.pin_input = self.pin_input;
        for item in self.context {
            use ContextKind::*;
            let role = match item.kind {
                Agent | Hook => Role::User,
                Additional | ToolOutput
                    if item.key.as_deref().is_some_and(|s| !s.trim().is_empty()) =>
                {
                    Role::Tool
                }
                Developer | Prefix | Initial | ResizeNotice => Role::System,
                _ => return Err(invalid()),
            };
            if item.pending && item.kind != Agent {
                return Err(invalid());
            }
            let mut message = Message::new(role, item.content);
            message.media = item.media;
            message.context = ContextMetadata {
                kind: item.kind,
                key: item.key,
                client_authored: matches!(item.kind, Developer | ToolOutput),
                retain_across_windows: item.retain_across_windows,
                retain_in_children: item.retain_in_children,
                pending: item.pending,
                ..Default::default()
            };
            config.input_context.push(message);
        }
        Ok(())
    }
}
