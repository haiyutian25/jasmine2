//! Claude 流式事件的对外类型。

use super::types::StreamEvent;

#[derive(Debug, Clone)]
pub struct ClaudeStreamEvent {
    inner: StreamEvent,
}

impl ClaudeStreamEvent {
    pub(crate) fn new(inner: StreamEvent) -> Self {
        Self { inner }
    }

    /// 增量文本；只认 `text_delta`，工具调用的增量由 `tool_json_delta` 单独暴露。
    pub fn text(&self) -> Option<&str> {
        match &self.inner {
            StreamEvent::ContentBlockDelta { delta }
                if delta.kind == "text_delta"
                    && !delta.text.as_deref().unwrap_or("").is_empty() =>
            {
                delta.text.as_deref()
            }
            _ => None,
        }
    }

    /// 思考增量（`thinking_delta`）。
    pub fn reasoning(&self) -> Option<&str> {
        match &self.inner {
            StreamEvent::ContentBlockDelta { delta }
                if delta.kind == "thinking_delta"
                    && !delta.thinking.as_deref().unwrap_or("").is_empty() =>
            {
                delta.thinking.as_deref()
            }
            _ => None,
        }
    }

    /// `content_block_start` 中工具块开始：返回 `(id, name)`。
    pub fn tool_use_start(&self) -> Option<(&str, &str)> {
        match &self.inner {
            StreamEvent::ContentBlockStart { content_block }
                if content_block.kind == "tool_use" =>
            {
                Some((
                    content_block.id.as_deref().unwrap_or(""),
                    content_block.name.as_deref().unwrap_or(""),
                ))
            }
            _ => None,
        }
    }

    /// 工具参数增量（`input_json_delta` 的 `partial_json`）。
    pub fn tool_json_delta(&self) -> Option<&str> {
        match &self.inner {
            StreamEvent::ContentBlockDelta { delta } if delta.kind == "input_json_delta" => delta
                .partial_json
                .as_deref()
                .filter(|text| !text.is_empty()),
            _ => None,
        }
    }

    /// 内容块结束标记。
    pub fn is_block_stop(&self) -> bool {
        matches!(self.inner, StreamEvent::ContentBlockStop)
    }

    /// 这一事件带的 token 用量：`message_start` 给输入，`message_delta` 给输出，
    /// 缺的那一半是 0，由调用方按字段取最大值合并。
    pub fn usage(&self) -> Option<ClaudeUsage> {
        match &self.inner {
            StreamEvent::MessageStart { message } => {
                message.usage.as_ref().map(|usage| ClaudeUsage {
                    input_tokens: usage.input_tokens,
                    output_tokens: usage.output_tokens,
                    cache_read_input_tokens: usage.cache_read_input_tokens,
                    cache_creation_input_tokens: usage.cache_creation_input_tokens,
                })
            }
            StreamEvent::MessageDelta { usage, .. } => usage.as_ref().map(|usage| ClaudeUsage {
                input_tokens: usage.input_tokens,
                output_tokens: usage.output_tokens,
                cache_read_input_tokens: usage.cache_read_input_tokens,
                cache_creation_input_tokens: usage.cache_creation_input_tokens,
            }),
            _ => None,
        }
    }

    /// `message_stop` 表示整条回复结束。
    pub fn is_finished(&self) -> bool {
        matches!(self.inner, StreamEvent::MessageStop)
    }

    pub fn failure(&self) -> Option<String> {
        match &self.inner {
            StreamEvent::Error { error } => {
                Some(error.message.clone().unwrap_or_else(|| "error".to_owned()))
            }
            _ => None,
        }
    }

    /// 流内错误类型（`overloaded_error` / `rate_limit_error` 等）。
    pub fn failure_kind(&self) -> Option<&str> {
        match &self.inner {
            StreamEvent::Error { error } => error.kind.as_deref(),
            _ => None,
        }
    }

    /// `message_delta` 给出的结束原因（`end_turn` / `max_tokens` / `refusal` 等）。
    pub fn stop_reason(&self) -> Option<&str> {
        match &self.inner {
            StreamEvent::MessageDelta {
                delta: Some(delta), ..
            } => delta.stop_reason.as_deref(),
            _ => None,
        }
    }
}

/// Claude 事件中的 token 用量（输入/输出/缓存读取/缓存写入）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ClaudeUsage {
    pub input_tokens: u32,
    pub output_tokens: u32,
    pub cache_read_input_tokens: u32,
    pub cache_creation_input_tokens: u32,
}
