//! Responses API 的线上 JSON 结构。
//!
//! 与 Chat Completions 的差别：输出是一串 `output` 条目，文本在 `content[].text` 里；
//! 用量字段叫 `input_tokens` / `output_tokens`；流式事件额外携带 `response.completed`
//! 的完整 `response` 对象（含最终 output 与 usage）。

use serde::Deserialize;

/// 流式事件：用 `type` 字段区分，未认识的类型落到 `Other`。
#[derive(Debug, Clone, Deserialize)]
#[serde(tag = "type")]
pub(crate) enum StreamEvent {
    #[serde(rename = "response.output_text.delta")]
    OutputTextDelta {
        #[serde(default)]
        delta: String,
    },
    #[serde(rename = "response.reasoning_text.delta")]
    ReasoningTextDelta {
        #[serde(default)]
        delta: String,
    },
    /// 推理摘要增量：OpenAI 推理模型默认只返回 summary 文本，同样作为思考内容展示。
    #[serde(rename = "response.reasoning_summary_text.delta")]
    ReasoningSummaryTextDelta {
        #[serde(default)]
        delta: String,
    },
    #[serde(rename = "response.output_item.added")]
    OutputItemAdded {
        #[serde(default)]
        item: Option<OutputItem>,
        #[serde(default)]
        output_index: Option<u32>,
    },
    #[serde(rename = "response.output_item.done")]
    OutputItemDone {
        #[serde(default)]
        item: Option<OutputItem>,
        #[serde(default)]
        output_index: Option<u32>,
    },
    #[serde(rename = "response.function_call_arguments.delta")]
    FunctionCallArgumentsDelta {
        #[serde(default)]
        item_id: Option<String>,
        #[serde(default)]
        delta: String,
    },
    #[serde(rename = "response.function_call_arguments.done")]
    FunctionCallArgumentsDone {
        #[serde(default)]
        item_id: Option<String>,
        #[serde(default)]
        arguments: String,
    },
    #[serde(rename = "response.completed")]
    Completed {
        #[serde(default)]
        response: Option<ResponseObject>,
    },
    /// 被服务端截断（例如推理吃光 `max_output_tokens`）或内容过滤：流会就此结束。
    #[serde(rename = "response.incomplete")]
    Incomplete {
        #[serde(default)]
        response: Option<ResponseObject>,
    },
    #[serde(rename = "response.failed")]
    Failed {
        #[serde(default)]
        message: Option<String>,
        #[serde(default)]
        code: Option<String>,
        #[serde(default)]
        response: Option<ResponseObject>,
    },
    #[serde(rename = "error")]
    Error {
        #[serde(default)]
        error: Option<ResponseError>,
        #[serde(default)]
        message: Option<String>,
        #[serde(default)]
        code: Option<String>,
    },
    #[serde(other)]
    Other,
}

/// `response.completed` / `response.incomplete` 里的终态 response 对象。
#[derive(Debug, Clone, Default, Deserialize)]
pub(crate) struct ResponseObject {
    #[serde(default)]
    pub incomplete_details: Option<IncompleteDetails>,
    #[serde(default)]
    pub error: Option<ResponseError>,
    #[serde(default)]
    pub output: Vec<OutputItem>,
    #[serde(default)]
    pub usage: Option<ResponseUsageWire>,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub(crate) struct IncompleteDetails {
    #[serde(default)]
    pub reason: Option<String>,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub(crate) struct ResponseError {
    #[serde(default)]
    pub code: Option<String>,
    #[serde(default)]
    pub message: Option<String>,
}

#[derive(Debug, Clone, Copy, Default, Deserialize)]
pub(crate) struct ResponseUsageWire {
    #[serde(default)]
    pub input_tokens: u32,
    #[serde(default)]
    pub output_tokens: u32,
    #[serde(default)]
    pub input_tokens_details: Option<InputTokensDetails>,
    #[serde(default)]
    pub output_tokens_details: Option<OutputTokensDetails>,
}

#[derive(Debug, Clone, Copy, Default, Deserialize)]
pub(crate) struct InputTokensDetails {
    #[serde(default)]
    pub cached_tokens: u32,
}

#[derive(Debug, Clone, Copy, Default, Deserialize)]
pub(crate) struct OutputTokensDetails {
    #[serde(default)]
    pub reasoning_tokens: u32,
}

/// 扁平化的 output 条目：兼容 message / function_call / reasoning 等类型与未知条目，
/// 缺字段时不会让整条事件解析失败。
#[derive(Debug, Clone, Default, Deserialize)]
pub(crate) struct OutputItem {
    #[serde(rename = "type", default)]
    pub kind: Option<String>,
    #[serde(default)]
    pub id: Option<String>,
    #[serde(default)]
    pub call_id: Option<String>,
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub arguments: Option<String>,
    #[serde(default)]
    pub content: Vec<ContentPart>,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub(crate) struct ContentPart {
    #[serde(rename = "type", default)]
    pub kind: Option<String>,
    #[serde(default)]
    pub text: Option<String>,
    #[serde(default)]
    pub refusal: Option<String>,
}
