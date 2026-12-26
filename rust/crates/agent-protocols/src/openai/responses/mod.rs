//! OpenAI Responses API 协议（`POST /responses`）。

mod decoder;
mod event;
mod request;
mod types;

pub use decoder::decode;
pub use event::{ResponseFunctionCall, ResponseStreamEvent, ResponseUsage};
pub use request::{ToolDefinition, build_body, build_body_with_tools, endpoint};
