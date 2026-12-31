//! Provider 协议层：每个服务商维护自己的请求/响应结构与事件解析。
//!
//! 约束（与设计文档一致）：
//! - 只用 `agent_transport` 的通用能力（HTTP + SSE 事件），不碰字节流细节；
//! - 各家原生事件类型各自独立，不合并成公共枚举；
//! - 这里不依赖 Agent，Agent 反过来依赖这里。

pub mod claude;
pub mod gemini;
pub mod media;
pub mod openai;
pub mod reasoning;

/// 协议层错误：传输失败、解析失败、服务端业务错误。
#[derive(Debug, thiserror::Error)]
pub enum ProtocolError {
    #[error(transparent)]
    Transport(#[from] agent_transport::TransportError),

    #[error("协议解析失败：{0}")]
    Decode(String),

    #[error("服务端返回错误：{0}")]
    Api(String),
}

pub type ProtocolResult<T> = Result<T, ProtocolError>;

/// 拼接 baseUrl 与端点路径，容忍结尾多余的斜杠。
pub(crate) fn join_url(base_url: &str, path: &str) -> String {
    format!(
        "{}/{}",
        base_url.trim_end_matches('/'),
        path.trim_start_matches('/')
    )
}
