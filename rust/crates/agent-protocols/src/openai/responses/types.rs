//! Responses API 的线上 JSON 结构。
//!
//! 与 Chat Completions 的差别：输出是一串 `output` 条目，文本在 `content[].text` 里；
//! 用量字段叫 `input_tokens` / `output_tokens`。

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
    #[serde(rename = "response.completed")]
    Completed,
    /// 被服务端截断（例如推理吃光 `max_output_tokens`）：流会就此结束，但不算完成也不算失败。
    #[serde(rename = "response.incomplete")]
    Incomplete,
    #[serde(rename = "response.failed")]
    Failed {
        #[serde(default)]
        message: Option<String>,
    },
    #[serde(rename = "error")]
    Error {
        #[serde(default)]
        message: Option<String>,
    },
    #[serde(other)]
    Other,
}
