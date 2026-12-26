//! 通用传输层：HTTP 请求与 SSE 解析。
//!
//! 这一层不认识任何 AI 服务商：它只负责把字节流变成一个个 SSE 事件，
//! Provider 协议层再各自解释自己的事件格式。

pub mod http;
pub mod sse;

pub use http::{HttpClient, HttpConfig, StreamResponse, parse_retry_after_ms};
pub use sse::{EventStream, SseEvent, SseParser};

use std::future::Future;
use std::pin::Pin;
use std::time::Duration;

/// 可注入的流式传输端口：生产实现是 [`HttpClient`]，测试可注入 mock transport。
pub trait StreamTransport: Send + Sync {
    fn post_stream<'a>(
        &'a self,
        url: &'a str,
        headers: &'a [(&'a str, &'a str)],
        body: &'a serde_json::Value,
    ) -> Pin<Box<dyn Future<Output = TransportResult<StreamResponse>> + Send + 'a>>;

    fn stream_idle_timeout(&self) -> Duration;
}

impl StreamTransport for HttpClient {
    fn post_stream<'a>(
        &'a self,
        url: &'a str,
        headers: &'a [(&'a str, &'a str)],
        body: &'a serde_json::Value,
    ) -> Pin<Box<dyn Future<Output = TransportResult<StreamResponse>> + Send + 'a>> {
        Box::pin(HttpClient::post_stream(self, url, headers, body))
    }

    fn stream_idle_timeout(&self) -> Duration {
        HttpClient::stream_idle_timeout(self)
    }
}

/// 传输层统一错误：网络、超时、状态码与协议解析。
#[derive(Debug, thiserror::Error)]
pub enum TransportError {
    #[error("网络请求失败：{0}")]
    Network(#[from] reqwest::Error),

    #[error("请求超时：{0}")]
    Timeout(String),

    #[error("HTTP 状态码 {status}：{body}")]
    Status {
        status: u16,
        body: String,
        retry_after_ms: Option<u64>,
    },

    #[error("SSE 解析失败：{0}")]
    Sse(String),
}

impl TransportError {
    /// 是否属于可重试的瞬时故障（网络/超时/429/5xx，对齐 codex `RetryOn`）。
    pub fn is_retryable(&self) -> bool {
        match self {
            TransportError::Network(error) => !error.is_builder(),
            TransportError::Timeout(_) => true,
            TransportError::Status { status, .. } => matches!(status, 429 | 500..=599),
            TransportError::Sse(_) => false,
        }
    }

    /// 服务端通过 `Retry-After` 头建议的等待时长（毫秒）。
    pub fn retry_after_ms(&self) -> Option<u64> {
        match self {
            TransportError::Status { retry_after_ms, .. } => *retry_after_ms,
            _ => None,
        }
    }
}

pub type TransportResult<T> = Result<T, TransportError>;
