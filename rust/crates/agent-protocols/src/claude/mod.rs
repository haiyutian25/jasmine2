//! Claude（Anthropic Messages API）协议：`POST /v1/messages`。

mod decoder;
mod event;
mod request;
mod types;

pub use decoder::decode;
pub use event::{ClaudeStreamEvent, ClaudeUsage};
pub use request::{
    HEADERS, ToolDefinition, build_body, build_body_with_tools,
    build_body_with_tools_and_reasoning, endpoint,
};
