use crate::error::ProviderError;
use serde::{Deserialize, Serialize};

/// Token 用量（供应商不返回时为空），随轮次完成事件一起上报。
///
/// 字段对齐 codex `protocol::TokenUsage` 的常用部分：输入/输出之外保留
/// 缓存读取、缓存写入与 reasoning token，便于 Android 日志观测。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct TokenUsage {
    pub prompt_tokens: u64,
    pub completion_tokens: u64,
    #[serde(default)]
    pub cached_prompt_tokens: u64,
    #[serde(default)]
    pub cache_write_prompt_tokens: u64,
    #[serde(default)]
    pub reasoning_tokens: u64,
}

impl TokenUsage {
    pub fn total(&self) -> u64 {
        self.prompt_tokens + self.completion_tokens
    }

    /// 累加多轮模型调用的用量。
    pub fn accumulate(self, other: Option<Self>) -> Self {
        match other {
            Some(other) => Self {
                prompt_tokens: self.prompt_tokens + other.prompt_tokens,
                completion_tokens: self.completion_tokens + other.completion_tokens,
                cached_prompt_tokens: self.cached_prompt_tokens + other.cached_prompt_tokens,
                cache_write_prompt_tokens: self.cache_write_prompt_tokens
                    + other.cache_write_prompt_tokens,
                reasoning_tokens: self.reasoning_tokens + other.reasoning_tokens,
            },
            None => self,
        }
    }
}

/// 一次用户轮次的观测指标：耗时、首 token 时间、token 用量、重试与工具调用次数。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct TurnMetrics {
    pub turn_id: u64,
    pub latency_ms: u64,
    pub first_token_ms: Option<u64>,
    pub prompt_tokens: u64,
    pub completion_tokens: u64,
    pub cached_prompt_tokens: u64,
    pub cache_write_prompt_tokens: u64,
    pub reasoning_tokens: u64,
    pub has_usage: bool,
    pub retries: u32,
    pub model_calls: u32,
    pub tool_calls: u32,
    pub tool_rounds: u32,
    pub tool_wait_ms: u64,
    pub success: bool,
}

/// 每次模型调用及其后续工具组的独立指标，prompt_tokens 为供应商报告值。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct LoopMetrics {
    pub model_call: u32,
    pub model_ms: u64,
    pub prompt_tokens: Option<u64>,
    pub tool_calls: u32,
    pub tool_wait_ms: u64,
    pub tools_enabled: bool,
    pub success: bool,
}

/// 遥测端口：core 只认识这个端口，具体实现（指标、上报、埋点）在 `jasmine-telemetry`。
///
/// 实现必须是线程安全的；Agent 会在调用路径上同步触发这些回调，
/// 所以实现方不得做阻塞 IO。
pub trait TurnObserver: Send + Sync {
    fn on_turn_started(&self, turn_id: u64, input_chars: usize);

    fn on_turn_completed(&self, turn_id: u64, latency_ms: u64, usage: Option<TokenUsage>);

    fn on_turn_failed(&self, turn_id: u64, latency_ms: u64, error: &ProviderError);

    fn on_loop_metrics(&self, _metrics: &LoopMetrics) {}

    /// 轮次结束时的汇总指标（成功与失败都会调用）。
    fn on_turn_metrics(&self, _metrics: &TurnMetrics) {}
}
