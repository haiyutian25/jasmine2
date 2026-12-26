//! Gemini 的线上 JSON 结构。
//!
//! 与 OpenAI 的差别：对话在 `contents[].parts[]`，角色只有 `user` / `model`，
//! system prompt 单独放在 `systemInstruction`。

use serde::Deserialize;

/// Gemini 的 JSON 是 camelCase，字段名要逐个对齐。
#[derive(Debug, Clone, Deserialize)]
pub(crate) struct GenerateContentResponse {
    #[serde(default)]
    pub candidates: Vec<Candidate>,
    #[serde(default, rename = "usageMetadata")]
    pub usage_metadata: Option<UsageMetadata>,
    /// Gemini 的错误响应形如 `{"error": {"code": 429, "message": "...", "status": "..."}}`。
    #[serde(default)]
    pub error: Option<ApiFailure>,
}

#[derive(Debug, Clone, Deserialize)]
pub(crate) struct ApiFailure {
    #[serde(default)]
    pub code: Option<u16>,
    #[serde(default)]
    pub message: Option<String>,
    #[serde(default)]
    pub status: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub(crate) struct Candidate {
    #[serde(default)]
    pub content: Option<Content>,
    #[serde(default, rename = "finishReason")]
    pub finish_reason: Option<String>,
}

#[derive(Debug, Clone, Deserialize, Default)]
pub(crate) struct Content {
    #[serde(default)]
    pub parts: Vec<Part>,
}

#[derive(Debug, Clone, Deserialize)]
pub(crate) struct Part {
    #[serde(default)]
    pub text: Option<String>,
    /// Gemini thinking 模型的思考片段。
    #[serde(default)]
    pub thought: bool,
    /// 函数调用片段。
    #[serde(default, rename = "functionCall")]
    pub function_call: Option<FunctionCall>,
}

#[derive(Debug, Clone, Deserialize)]
pub(crate) struct FunctionCall {
    #[serde(default)]
    pub id: Option<String>,
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub args: Option<serde_json::Value>,
}

#[derive(Debug, Clone, Deserialize)]
pub(crate) struct UsageMetadata {
    #[serde(default, rename = "promptTokenCount")]
    pub prompt_token_count: u32,
    #[serde(default, rename = "candidatesTokenCount")]
    pub candidates_token_count: u32,
    #[serde(default, rename = "cachedContentTokenCount")]
    pub cached_content_token_count: u32,
    #[serde(default, rename = "thoughtsTokenCount")]
    pub thoughts_token_count: u32,
    #[serde(default, rename = "totalTokenCount")]
    pub total_token_count: u32,
}
