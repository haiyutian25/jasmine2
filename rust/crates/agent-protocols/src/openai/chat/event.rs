//! 流式 chunk 的对外类型与语义。
//!
//! 原生结构在 `types.rs`，这里只暴露「能读出什么」的那一小部分，
//! 不把 `choices`/`delta` 这些字段形状泄漏给上层。

use super::types::{StreamChunk, ToolCallDelta};

/// 流式响应中的错误对象（通常来自 200 响应体里的 `data: {"error": ...}`）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChatStreamFailure {
    pub message: String,
    pub kind: Option<String>,
    pub code: Option<String>,
    pub status: Option<u16>,
    pub headers: Option<std::collections::BTreeMap<String, String>>,
}

/// 单个 chunk 携带的累计 token 用量（开启 `include_usage` 时最后一片才有）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ChatUsage {
    pub prompt_tokens: u32,
    pub completion_tokens: u32,
    pub cached_prompt_tokens: u32,
    pub reasoning_tokens: u32,
}

/// Chat Completions 的单个流式 chunk。
#[derive(Debug, Clone)]
pub struct ChatStreamChunk {
    inner: StreamChunk,
}

impl ChatStreamChunk {
    pub(crate) fn new(inner: StreamChunk) -> Self {
        Self { inner }
    }

    /// 这一段新增的文本；纯角色切换或结束标记时为 `None`。
    pub fn text(&self) -> Option<&str> {
        self.inner
            .choices
            .first()
            .and_then(|choice| choice.delta.content.as_deref())
            .filter(|text| !text.is_empty())
    }

    /// 这一段新增的思考内容；非推理模型或已进入正文阶段时为 `None`。
    ///
    /// 推理模型会先把整段思考流出来，这段时间 `text()` 一直是 `None`，
    /// 上层可以用它判断「正在思考」而不是「没有响应」。
    pub fn reasoning(&self) -> Option<&str> {
        self.inner
            .choices
            .first()
            .and_then(|choice| choice.delta.reasoning_content.as_deref())
            .filter(|text| !text.is_empty())
    }

    /// 这一片新增的工具调用分片（OpenAI 流式函数调用）。
    pub fn tool_calls(&self) -> &[ToolCallDelta] {
        match self.inner.choices.first() {
            Some(choice) => &choice.delta.tool_calls,
            None => &[],
        }
    }

    /// 服务端给出的结束原因（`stop` / `length` 等）；还没结束时为 `None`。
    pub fn finish_reason(&self) -> Option<&str> {
        self.inner
            .choices
            .iter()
            .find_map(|choice| choice.finish_reason.as_deref())
    }

    /// 服务端是否已给出结束原因。
    ///
    /// 它只表示「流要结束了」，不代表回复完整——撞到上限时同样为真，
    /// 判断是否被截断要用 [`is_truncated`](Self::is_truncated)。
    pub fn is_finished(&self) -> bool {
        self.finish_reason().is_some()
    }

    /// 这一片带的 token 用量；只有开启 `include_usage` 时最后一片才有。
    pub fn usage(&self) -> Option<ChatUsage> {
        self.inner.usage.as_ref().map(|usage| ChatUsage {
            prompt_tokens: usage.prompt_tokens,
            completion_tokens: usage.completion_tokens,
            cached_prompt_tokens: usage
                .prompt_tokens_details
                .as_ref()
                .map(|details| details.cached_tokens)
                .unwrap_or(0),
            reasoning_tokens: usage
                .completion_tokens_details
                .as_ref()
                .map(|details| details.reasoning_tokens)
                .unwrap_or(0),
        })
    }

    /// 流内错误对象；正常数据片为 `None`。
    pub fn failure(&self) -> Option<ChatStreamFailure> {
        let error = self.inner.error.as_ref()?;
        let code = match &error.code {
            Some(serde_json::Value::String(text)) => Some(text.clone()),
            Some(serde_json::Value::Null) | None => None,
            Some(other) => Some(other.to_string()),
        };
        Some(ChatStreamFailure {
            message: error
                .message
                .clone()
                .unwrap_or_else(|| "provider stream error".to_owned()),
            kind: error.kind.clone(),
            code,
            status: error.status,
            headers: error.headers.clone(),
        })
    }

    /// 是否因为 token 上限被截断，语义等同于 Responses 的
    /// [`ResponseStreamEvent::is_incomplete`](super::super::responses::ResponseStreamEvent::is_incomplete)。
    pub fn is_truncated(&self) -> bool {
        is_truncated_reason(self.finish_reason())
    }
}

/// `length` 是各家 OpenAI 兼容服务统一的「撞到上限」标记。
fn is_truncated_reason(reason: Option<&str>) -> bool {
    matches!(reason, Some("length"))
}
