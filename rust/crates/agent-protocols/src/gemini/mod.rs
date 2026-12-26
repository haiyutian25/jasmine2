//! Gemini 协议：`generateContent` / `streamGenerateContent?alt=sse`。

mod decoder;
mod event;
mod request;
mod types;

pub use decoder::decode;
pub use event::{GeminiFunctionCall, GeminiStreamEvent, GeminiStreamFailure, GeminiUsage};
pub use request::{ToolDefinition, build_body, build_body_with_tools, endpoint};
