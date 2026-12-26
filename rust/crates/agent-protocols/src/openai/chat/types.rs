//! Chat Completions 的线上 JSON 结构。
//!
//! 只包含当前用得到的字段；未用到的字段忽略，避免服务商加字段就解析失败。

use serde::Deserialize;

#[derive(Debug, Clone, Deserialize)]
pub(crate) struct Usage {
    #[serde(default)]
    pub prompt_tokens: u32,
    #[serde(default)]
    pub completion_tokens: u32,
    #[serde(default)]
    pub prompt_tokens_details: Option<PromptTokensDetails>,
    #[serde(default)]
    pub completion_tokens_details: Option<CompletionTokensDetails>,
}

#[derive(Debug, Clone, Deserialize)]
pub(crate) struct PromptTokensDetails {
    #[serde(default)]
    pub cached_tokens: u32,
}

#[derive(Debug, Clone, Deserialize)]
pub(crate) struct CompletionTokensDetails {
    #[serde(default)]
    pub reasoning_tokens: u32,
}

/// 流式响应的单个 chunk。
#[derive(Debug, Clone, Deserialize)]
pub(crate) struct StreamChunk {
    #[serde(default)]
    pub choices: Vec<StreamChoice>,
    /// 只在 `stream_options.include_usage` 打开时，最后一片才带。
    #[serde(default)]
    pub usage: Option<Usage>,
    /// 部分服务商会在 200 流的 data 中下发错误对象。
    #[serde(default)]
    pub error: Option<StreamError>,
}

/// 流内错误对象（OpenAI 兼容服务商格式不完全统一，字段一律可选）。
#[derive(Debug, Clone, Deserialize)]
pub(crate) struct StreamError {
    #[serde(default)]
    pub message: Option<String>,
    #[serde(default, rename = "type")]
    pub kind: Option<String>,
    #[serde(default)]
    pub code: Option<serde_json::Value>,
    #[serde(default)]
    pub status: Option<u16>,
    /// 部分服务商会在流内错误对象上附带 headers（含 `Retry-After`）。
    #[serde(default)]
    pub headers: Option<std::collections::BTreeMap<String, String>>,
}

#[derive(Debug, Clone, Deserialize)]
pub(crate) struct StreamChoice {
    #[serde(default)]
    pub delta: Delta,
    #[serde(default)]
    pub finish_reason: Option<String>,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub(crate) struct Delta {
    #[serde(default)]
    pub content: Option<String>,
    /// 推理阶段的思考片段；推理模型会把这段先流完再流 `content`。
    #[serde(default)]
    pub reasoning_content: Option<String>,
    /// 函数调用的增量分片；同一 index 的分片由上层拼接。
    #[serde(default)]
    pub tool_calls: Vec<ToolCallDelta>,
}

/// 一轮工具调用增量中，单个调用槽的片段。
#[derive(Debug, Clone, Default, Deserialize)]
pub struct ToolCallDelta {
    #[serde(default)]
    pub index: u32,
    #[serde(default)]
    pub id: Option<String>,
    #[serde(default)]
    pub function: Option<FunctionCallDelta>,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct FunctionCallDelta {
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub arguments: Option<String>,
}
