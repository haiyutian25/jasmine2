//! OpenAI Chat Completions 协议（`POST /chat/completions`）。
//!
//! 只处理 `stream: true` 的 SSE 分片；完整回复由调用方按增量拼接。

mod decoder;
mod event;
mod request;
mod types;

pub use decoder::decode;
pub use event::{ChatStreamChunk, ChatStreamFailure, ChatUsage};
pub use request::{
    ToolDefinition, build_body, build_body_with_tools, build_body_with_tools_and_reasoning,
    endpoint,
};
pub use types::{FunctionCallDelta, ToolCallDelta};
