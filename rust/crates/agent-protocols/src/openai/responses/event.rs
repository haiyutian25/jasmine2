//! Responses 流式事件的对外类型。
//!
//! 原生事件很多（生命周期、内容块、工具调用……），这里只暴露上层真正需要的信息：
//! 增量文本/思考、工具调用、终态（completed / incomplete / failed）与用量。

use super::types::{OutputItem, ResponseObject, ResponseUsageWire, StreamEvent};

/// 一段正文增量 / 思考增量。
#[derive(Debug, Clone)]
pub struct ResponseStreamEvent {
    inner: StreamEvent,
}

/// Responses 的函数调用条目（对应 `output[]` 中 `type == "function_call"`）。
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ResponseFunctionCall {
    /// 服务端分配的 output item id（用于关联 `function_call_arguments.*` 事件）。
    pub item_id: Option<String>,
    /// 工具调用 id（回灌 `function_call_output.call_id` 时使用）。
    pub call_id: Option<String>,
    pub name: String,
    pub arguments: String,
}

/// Responses 终态 response 里携带的 token 用量（`input_tokens` / `output_tokens`）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ResponseUsage {
    pub prompt_tokens: u32,
    pub completion_tokens: u32,
    pub cached_prompt_tokens: u32,
    pub reasoning_tokens: u32,
}

impl ResponseStreamEvent {
    pub(crate) fn new(inner: StreamEvent) -> Self {
        Self { inner }
    }

    /// 增量文本；只有 `response.output_text.delta` 会带。
    pub fn text(&self) -> Option<&str> {
        match &self.inner {
            StreamEvent::OutputTextDelta { delta } if !delta.is_empty() => Some(delta),
            _ => None,
        }
    }

    /// 增量思考内容；`reasoning_text.delta` 与推理摘要 `reasoning_summary_text.delta` 都算。
    pub fn reasoning(&self) -> Option<&str> {
        match &self.inner {
            StreamEvent::ReasoningTextDelta { delta }
            | StreamEvent::ReasoningSummaryTextDelta { delta }
                if !delta.is_empty() =>
            {
                Some(delta)
            }
            _ => None,
        }
    }

    /// 整条回复是否已完成。
    pub fn is_completed(&self) -> bool {
        matches!(self.inner, StreamEvent::Completed { .. })
    }

    /// 整条回复是否被服务端截断或内容过滤。
    pub fn is_incomplete(&self) -> bool {
        matches!(self.inner, StreamEvent::Incomplete { .. })
    }

    /// 失败原因；没有失败就是 `None`。
    pub fn failure(&self) -> Option<String> {
        match &self.inner {
            StreamEvent::Failed {
                message,
                code,
                response,
            } => {
                let nested = response.as_ref().and_then(|value| value.error.as_ref());
                Some(
                    nested
                        .and_then(|error| error.message.clone())
                        .or_else(|| message.clone())
                        .or_else(|| nested.and_then(|error| error.code.clone()))
                        .or_else(|| code.clone())
                        .unwrap_or_else(|| "response.failed".to_owned()),
                )
            }
            StreamEvent::Error {
                message,
                code,
                error,
            } => Some(
                error
                    .as_ref()
                    .and_then(|e| e.message.clone())
                    .or_else(|| message.clone())
                    .or_else(|| error.as_ref().and_then(|e| e.code.clone()))
                    .or_else(|| code.clone())
                    .unwrap_or_else(|| "error".to_owned()),
            ),
            _ => None,
        }
    }

    /// 失败事件的错误码（用于映射 `context_length_exceeded` / `rate_limit_exceeded` 等）。
    pub fn failure_code(&self) -> Option<String> {
        match &self.inner {
            StreamEvent::Failed { code, response, .. } => response
                .as_ref()
                .and_then(|value| value.error.as_ref())
                .and_then(|error| error.code.clone())
                .or_else(|| code.clone()),
            StreamEvent::Error { code, error, .. } => error
                .as_ref()
                .and_then(|e| e.code.clone())
                .or_else(|| code.clone()),
            _ => None,
        }
    }

    /// 终态 response（completed / incomplete 事件里的 `response` 字段）。
    fn terminal_response(&self) -> Option<&ResponseObject> {
        match &self.inner {
            StreamEvent::Completed { response } | StreamEvent::Incomplete { response } => {
                response.as_ref()
            }
            _ => None,
        }
    }

    /// 终态事件携带的 token 用量。
    pub fn usage(&self) -> Option<ResponseUsage> {
        let usage = self.terminal_response()?.usage.as_ref()?;
        Some(usage_from_wire(*usage))
    }

    pub fn output_index(&self) -> Option<u32> {
        match &self.inner {
            StreamEvent::OutputItemAdded { output_index, .. }
            | StreamEvent::OutputItemDone { output_index, .. } => *output_index,
            _ => None,
        }
    }

    /// `response.output_item.added` / `done` 里的函数调用条目（其它条目返回 `None`）。
    pub fn function_call_item(&self) -> Option<ResponseFunctionCall> {
        let item = match &self.inner {
            StreamEvent::OutputItemAdded { item, .. }
            | StreamEvent::OutputItemDone { item, .. } => item.as_ref()?,
            _ => return None,
        };
        function_call_from_item(item)
    }

    /// `response.function_call_arguments.delta`：`(item_id, 增量参数)`。
    pub fn function_call_arguments_delta(&self) -> Option<(&str, &str)> {
        match &self.inner {
            StreamEvent::FunctionCallArgumentsDelta { item_id, delta } if !delta.is_empty() => {
                item_id.as_deref().map(|id| (id, delta.as_str()))
            }
            _ => None,
        }
    }

    /// `response.function_call_arguments.done`：完整的函数参数。
    pub fn function_call_arguments_done(&self) -> Option<(&str, &str)> {
        match &self.inner {
            StreamEvent::FunctionCallArgumentsDone { item_id, arguments } => {
                item_id.as_deref().map(|id| (id, arguments.as_str()))
            }
            _ => None,
        }
    }

    /// 终态 response 完整 `output` 里的全部函数调用（权威结果，含最终参数）。
    pub fn terminal_function_calls(&self) -> Vec<ResponseFunctionCall> {
        let Some(response) = self.terminal_response() else {
            return Vec::new();
        };
        response
            .output
            .iter()
            .filter_map(function_call_from_item)
            .collect()
    }

    /// 终态 response 完整 `output` 里拼接出的正文文本（用于没有增量的网关兜底）。
    pub fn terminal_text(&self) -> Option<String> {
        let response = self.terminal_response()?;
        let mut text = String::new();
        let mut has_message = false;
        for item in &response.output {
            if item.kind.as_deref() != Some("message") {
                continue;
            }
            has_message = true;
            for part in &item.content {
                if matches!(part.kind.as_deref(), Some("output_text" | "text")) {
                    if let Some(fragment) = &part.text {
                        text.push_str(fragment);
                    }
                }
            }
        }
        has_message.then_some(text)
    }

    /// 终态 response 里模型拒答的原因（`content[].type == "refusal"`）。
    pub fn terminal_refusal(&self) -> Option<String> {
        let response = self.terminal_response()?;
        for item in &response.output {
            if item.kind.as_deref() != Some("message") {
                continue;
            }
            for part in &item.content {
                if part.kind.as_deref() == Some("refusal") {
                    if let Some(refusal) = part.refusal.as_deref().or(part.text.as_deref()) {
                        if !refusal.is_empty() {
                            return Some(refusal.to_string());
                        }
                    }
                }
            }
        }
        None
    }

    /// 截断原因（`response.incomplete_details.reason`，如 `max_output_tokens` / `content_filter`）。
    pub fn incomplete_reason(&self) -> Option<&str> {
        match &self.inner {
            StreamEvent::Incomplete { response } => response
                .as_ref()
                .and_then(|value| value.incomplete_details.as_ref())
                .and_then(|details| details.reason.as_deref()),
            _ => None,
        }
    }
}

fn function_call_from_item(item: &OutputItem) -> Option<ResponseFunctionCall> {
    if item.kind.as_deref() != Some("function_call") {
        return None;
    }
    Some(ResponseFunctionCall {
        item_id: item.id.clone(),
        call_id: item.call_id.clone(),
        name: item.name.clone().unwrap_or_default(),
        arguments: item.arguments.clone().unwrap_or_default(),
    })
}

fn usage_from_wire(usage: ResponseUsageWire) -> ResponseUsage {
    ResponseUsage {
        prompt_tokens: usage.input_tokens,
        completion_tokens: usage.output_tokens,
        cached_prompt_tokens: usage
            .input_tokens_details
            .map(|details| details.cached_tokens)
            .unwrap_or(0),
        reasoning_tokens: usage
            .output_tokens_details
            .map(|details| details.reasoning_tokens)
            .unwrap_or(0),
    }
}
