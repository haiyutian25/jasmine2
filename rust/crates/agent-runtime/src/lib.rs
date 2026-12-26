//! 运行时：消费 FFI 传入的同一份装配产物字节，驱动 ReAct 循环、工具调度、权限强制与取消。

pub mod provider;
pub mod registry;
pub mod session;

pub use provider::{
    ChatRequest, ChatResponse, ChatSink, HttpProvider, ModelError, ModelProvider, RetryConfig,
};
pub use registry::ToolRegistry;
pub use session::{
    DEFAULT_TOOL_TIMEOUT_MS, HistorySink, MAX_TOOL_OUTPUT_TOKENS, RuntimeConfig, RuntimeError,
    SessionListener, SessionOutcome, check_session_ready, estimate_tokens, isolate_tool_output,
    run_session, run_session_with_history, run_session_with_history_collect,
    run_session_with_history_persisting, run_session_with_observer, truncate_tokens,
    verify_artifact,
};
