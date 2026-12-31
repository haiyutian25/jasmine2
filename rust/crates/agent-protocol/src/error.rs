use crate::TokenUsage;
use serde::Deserialize;
use thiserror::Error;

/// 重试策略（与 codex 的 RetryPolicy 对应）：
/// - `Never`：终止性错误，不重试；
/// - `ServerDirected`：仅按服务端 `Retry-After` 建议重试，没有建议则不重试；
/// - `Backoff`：服务端建议优先，否则使用指数退避 + 抖动。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RetryPolicy {
    Never,
    ServerDirected,
    Backoff,
}

/// Only a confirmed aggregate limit permits evicting historical clips.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
pub enum AudioInputErrorKind {
    CombinedTooLarge,
    RecordingTooLong,
    Recording,
    UnknownSizeLimit,
}

pub const UNKNOWN_INPUT_FILE: &str = "Invalid input: Unknown `file_id` in input content.";

/// 供应商错误。所有变体都是可序列化文本，便于跨 FFI 边界传递与上报。
#[derive(Debug, Clone, Error, Deserialize)]
pub enum ProviderError {
    #[error("invalid provider configuration: {0}")]
    Config(String),
    #[error("transport failure: {0}")]
    Transport(String),
    #[error("provider returned HTTP {status}: {body}")]
    Http { status: u16, body: String },
    #[error("rate limited by provider: {message}")]
    RateLimitExceeded {
        message: String,
        retry_after_ms: Option<u64>,
    },
    #[error("provider overloaded: {message}")]
    ServerOverloaded {
        message: String,
        retry_after_ms: Option<u64>,
    },
    #[error("context window exceeded: {0}")]
    ContextWindowExceeded(String),
    #[error("quota exceeded: {0}")]
    QuotaExceeded(String),
    #[error("response blocked by content filter")]
    ContentFilter,
    #[error("response blocked by content policy: {0}")]
    ContentPolicyViolation(String),
    #[error("incomplete provider response: {reason}")]
    ResponseIncomplete {
        reason: String,
        usage: Option<TokenUsage>,
    },
    #[error("invalid request to provider: {0}")]
    InvalidRequest(String),
    #[error("invalid audio input: {message}")]
    InvalidAudioInput {
        kind: AudioInputErrorKind,
        message: String,
    },
    #[error("stream error: {0}")]
    Stream(String),
    #[error("failed to decode provider response: {0}")]
    Decode(String),
    #[error("runtime failure: {0}")]
    Runtime(String),
    #[error("request cancelled")]
    Cancelled,
}

impl ProviderError {
    pub fn retry_policy(&self) -> RetryPolicy {
        match self {
            // 与 codex protocol/src/error.rs 的 RetryPolicy 分类保持一致。
            ProviderError::Stream(_)
            | ProviderError::RateLimitExceeded { .. }
            | ProviderError::Transport(_) => RetryPolicy::Backoff,
            ProviderError::ServerOverloaded { .. } => RetryPolicy::ServerDirected,
            ProviderError::Http {
                status: 429 | 500..=599,
                ..
            } => RetryPolicy::Backoff,
            ProviderError::ContentFilter
            | ProviderError::Config(_)
            | ProviderError::Http { .. }
            | ProviderError::ContextWindowExceeded(_)
            | ProviderError::QuotaExceeded(_)
            | ProviderError::ContentPolicyViolation(_)
            | ProviderError::ResponseIncomplete { .. }
            | ProviderError::InvalidRequest(_)
            | ProviderError::InvalidAudioInput { .. }
            | ProviderError::Decode(_)
            | ProviderError::Runtime(_)
            | ProviderError::Cancelled => RetryPolicy::Never,
        }
    }

    /// 服务端建议的重试等待时长（毫秒）。
    pub fn retry_after_ms(&self) -> Option<u64> {
        match self {
            ProviderError::RateLimitExceeded { retry_after_ms, .. }
            | ProviderError::ServerOverloaded { retry_after_ms, .. } => *retry_after_ms,
            _ => None,
        }
    }

    /// 错误中携带的 token 用量（例如不完整回复仍会保留 usage）。
    pub fn token_usage(&self) -> Option<TokenUsage> {
        match self {
            ProviderError::ResponseIncomplete { usage, .. } => *usage,
            _ => None,
        }
    }

    pub fn is_combined_audio_limit(&self) -> bool {
        matches!(
            self,
            Self::InvalidAudioInput {
                kind: AudioInputErrorKind::CombinedTooLarge,
                ..
            }
        )
    }

    pub fn is_rejected_recording(&self) -> bool {
        matches!(
            self,
            Self::InvalidAudioInput {
                kind: AudioInputErrorKind::Recording | AudioInputErrorKind::RecordingTooLong,
                ..
            }
        )
    }

    pub fn is_unknown_file(&self) -> bool {
        matches!(self, Self::Http { status: 404, body } if body.trim() == UNKNOWN_INPUT_FILE)
    }
}
