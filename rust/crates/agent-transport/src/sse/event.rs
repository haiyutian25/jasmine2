//! 一个通用 SSE 事件。
//!
//! 只承载传输协议里定义得出来的字段；怎么解释 `data` 是 Provider 的事。

/// SSE 规范里的一次事件派发。
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct SseEvent {
    /// `event:` 字段；没有时按规范当作 `message`，这里保留 `None` 让上层自己决定。
    pub event: Option<String>,
    /// 多行 `data:` 用换行拼接后的内容。
    pub data: String,
    /// `id:` 字段，用于断线续传。
    pub id: Option<String>,
    /// `retry:` 字段，服务端建议的重连间隔（毫秒）。
    pub retry: Option<u64>,
}

impl SseEvent {
    /// 事件名，缺省时按 SSE 规范当作 `message`。
    pub fn name(&self) -> &str {
        self.event.as_deref().unwrap_or("message")
    }
}
