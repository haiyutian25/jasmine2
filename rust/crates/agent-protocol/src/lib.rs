//! 领域协议层：被 core / model / telemetry / ffi 共同依赖的最小契约。
//!
//! - [`message`]：对话消息模型
//! - [`error`]：供应商错误（跨层、跨 FFI 传递）
//! - [`event`]：轮次事件端口，`telemetry` 提供实现
//! - [`provider`]：供应商协议标识（OpenAI / Anthropic / Gemini）
//!
//! 这一层不依赖任何网络、平台或具体供应商。

pub mod error;
pub mod event;
pub mod message;
pub mod provider;

pub use error::{ProviderError, RetryPolicy};
pub use event::{LoopMetrics, TokenUsage, TurnMetrics, TurnObserver};
pub use message::{Message, Role, ToolCall, now_millis};
pub use provider::ProviderProtocol;
