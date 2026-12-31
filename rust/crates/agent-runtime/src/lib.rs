//! 运行时：消费 FFI 传入的同一份装配产物字节，驱动 ReAct 循环、工具调度、权限强制与取消。

pub mod compact;
pub mod compact_media;
pub mod context_budget;
pub mod provider;
pub mod registry;
mod scheduler;
pub mod session;
mod token_utils;

pub use provider::{
    ChatRequest, ChatResponse, ChatSink, HttpProvider, ModelError, ModelProvider, RetryConfig,
};
pub use registry::ToolRegistry;
pub use session::{
    BASE_INSTRUCTIONS, HistorySink, RuntimeConfig, RuntimeError, SessionListener, SessionOutcome,
    check_session_ready, estimate_tokens, isolate_tool_output, run_session,
    run_session_with_history, run_session_with_history_collect,
    run_session_with_history_persisting, run_session_with_observer, verify_artifact,
};
