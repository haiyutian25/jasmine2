//! Gemini 流式片段。
//!
//! 它的 SSE 没有事件名，每个 `data:` 就是一份完整的 `GenerateContentResponse`，
//! 增量文本需要上层自己拼接。

use super::types::GenerateContentResponse;

#[derive(Debug, Clone)]
pub struct GeminiStreamEvent {
    inner: GenerateContentResponse,
}

impl GeminiStreamEvent {
    pub(crate) fn new(inner: GenerateContentResponse) -> Self {
        Self { inner }
    }

    /// 这一片里的正文文本（跳过 thought 思考片段）。
    pub fn text(&self) -> Option<String> {
        let joined: String = self
            .content_parts()
            .filter(|part| !part.thought)
            .filter_map(|part| part.text.as_deref())
            .collect();
        (!joined.is_empty()).then_some(joined)
    }

    /// 思考片段文本（Gemini thinking 模型）。
    pub fn reasoning(&self) -> Option<String> {
        let joined: String = self
            .content_parts()
            .filter(|part| part.thought)
            .filter_map(|part| part.text.as_deref())
            .collect();
        if joined.is_empty() {
            None
        } else {
            Some(joined)
        }
    }

    /// 这一片里的函数调用（Gemini 每片给完整调用参数）。
    pub fn function_calls(&self) -> Vec<GeminiFunctionCall> {
        self.content_parts()
            .filter_map(|part| part.function_call.as_ref())
            .filter_map(|call| {
                let name = call.name.clone().filter(|name| !name.is_empty())?;
                let args = call.args.clone().unwrap_or_else(|| serde_json::json!({}));
                Some(GeminiFunctionCall {
                    id: call.id.clone(),
                    name,
                    arguments: args.to_string(),
                })
            })
            .collect()
    }

    fn content_parts(&self) -> impl Iterator<Item = &super::types::Part> {
        self.inner
            .candidates
            .first()
            .and_then(|candidate| candidate.content.as_ref())
            .map(|content| content.parts.iter())
            .into_iter()
            .flatten()
    }

    /// 这一片带的 token 用量；Gemini 每片都是累计值，取最后一片即可。
    pub fn usage(&self) -> Option<GeminiUsage> {
        self.inner.usage_metadata.as_ref().map(|usage| GeminiUsage {
            prompt_tokens: usage.prompt_token_count,
            completion_tokens: usage.candidates_token_count,
            cached_prompt_tokens: usage.cached_content_token_count,
            reasoning_tokens: usage.thoughts_token_count,
            total_tokens: usage.total_token_count,
        })
    }

    /// 是否已给出结束原因。
    pub fn is_finished(&self) -> bool {
        self.inner
            .candidates
            .first()
            .is_some_and(|candidate| candidate.finish_reason.is_some())
    }

    /// 结束原因（`STOP` / `MAX_TOKENS` / `SAFETY` 等）。
    pub fn finish_reason(&self) -> Option<&str> {
        self.inner
            .candidates
            .first()
            .and_then(|candidate| candidate.finish_reason.as_deref())
    }

    /// 流内错误对象。
    pub fn failure(&self) -> Option<GeminiStreamFailure> {
        let error = self.inner.error.as_ref()?;
        Some(GeminiStreamFailure {
            message: error
                .message
                .clone()
                .unwrap_or_else(|| "gemini stream error".to_owned()),
            status: error.status.clone(),
            code: error.code,
        })
    }
}

/// Gemini 流内错误。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GeminiStreamFailure {
    pub message: String,
    pub status: Option<String>,
    pub code: Option<u16>,
}

/// Gemini 流式片段的 token 用量。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct GeminiUsage {
    pub prompt_tokens: u32,
    pub completion_tokens: u32,
    pub cached_prompt_tokens: u32,
    pub reasoning_tokens: u32,
    pub total_tokens: u32,
}

/// Gemini 流式片段中的函数调用。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GeminiFunctionCall {
    pub id: Option<String>,
    pub name: String,
    pub arguments: String,
}
