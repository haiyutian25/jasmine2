use serde::{Deserialize, Serialize};

/// 对话参与者角色，序列化为 OpenAI 兼容的小写字符串。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Role {
    System,
    User,
    Assistant,
    Tool,
}

impl Role {
    pub fn as_str(self) -> &'static str {
        match self {
            Role::System => "system",
            Role::User => "user",
            Role::Assistant => "assistant",
            Role::Tool => "tool",
        }
    }
}

impl std::fmt::Display for Role {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

/// 一次工具调用：模型给出的调用 ID、函数名与原始 JSON 参数文本。
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct ToolCall {
    pub id: String,
    pub name: String,
    pub arguments: String,
}

/// 一条消息。`timestamp_ms` 便于上层做审计与遥测对齐。
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Message {
    pub role: Role,
    pub content: String,
    pub timestamp_ms: u64,
    #[serde(default)]
    pub tool_calls: Vec<ToolCall>,
    #[serde(default)]
    pub tool_call_id: Option<String>,
    /// Display metadata is separate from the protocol body. Old history has neither flag.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tool_is_error: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tool_truncated: Option<bool>,
    /// 助手消息的思考内容原文（OpenAI/DeepSeek 的 `reasoning_content`）。
    /// 带工具的历史轮次需要原样回传给模型（否则 DeepSeek 思考模式会返回 400）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reasoning_content: Option<String>,
}

impl Message {
    pub fn new(role: Role, content: impl Into<String>) -> Self {
        Self {
            role,
            content: content.into(),
            timestamp_ms: now_millis(),
            tool_calls: Vec::new(),
            tool_call_id: None,
            tool_is_error: None,
            tool_truncated: None,
            reasoning_content: None,
        }
    }

    pub fn system(content: impl Into<String>) -> Self {
        Self::new(Role::System, content)
    }

    pub fn user(content: impl Into<String>) -> Self {
        Self::new(Role::User, content)
    }

    pub fn assistant(content: impl Into<String>) -> Self {
        Self::new(Role::Assistant, content)
    }

    pub fn assistant_with_tool_calls(
        content: impl Into<String>,
        tool_calls: Vec<ToolCall>,
    ) -> Self {
        let mut message = Self::assistant(content);
        message.tool_calls = tool_calls;
        message
    }

    pub fn tool_result(tool_call_id: impl Into<String>, content: impl Into<String>) -> Self {
        let mut message = Self::new(Role::Tool, content);
        message.tool_call_id = Some(tool_call_id.into());
        message
    }
}

/// 单调性无关，仅用于展示与日志对齐；取不到系统时间时退化为 0。
pub fn now_millis() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

/// 兼容旧版本中断在工具调用与结果之间的记录。只关联紧随助手消息的
/// 结果，同一 ID 可以在不同轮次复用。保留正文及已完成的调用，不重放工具。
pub fn repair_tool_history(messages: &mut Vec<Message>) {
    if !messages
        .iter()
        .any(|m| m.role == Role::Tool || !m.tool_calls.is_empty())
    {
        return;
    }
    let mut iter = std::mem::take(messages).into_iter().peekable();
    while let Some(mut message) = iter.next() {
        if message.role == Role::Tool {
            continue;
        }
        if message.role != Role::Assistant || message.tool_calls.is_empty() {
            messages.push(message);
            continue;
        }

        let mut results = std::collections::HashMap::new();
        while let Some(result) = iter.next_if(|m| m.role == Role::Tool) {
            if let Some(id) = result.tool_call_id.clone() {
                results.entry(id).or_insert(result);
            }
        }
        let mut paired = Vec::new();
        message.tool_calls.retain(|call| {
            if call.id.trim().is_empty() {
                return false;
            }
            if let Some(result) = results.remove(&call.id) {
                paired.push(result);
                return true;
            }
            false
        });
        if !message.tool_calls.is_empty() || !message.content.is_empty() {
            messages.push(message);
            messages.extend(paired);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn role_serializes_lowercase() {
        assert_eq!(
            serde_json::to_string(&Role::Assistant).unwrap(),
            "\"assistant\""
        );
        assert_eq!(Role::User.as_str(), "user");
        assert_eq!(Role::Tool.as_str(), "tool");
    }

    #[test]
    fn constructors_keep_role() {
        assert_eq!(Message::user("hi").role, Role::User);
        assert_eq!(Message::assistant("yo").role, Role::Assistant);
    }

    #[test]
    fn repair_tool_history_pairs_by_call_id_and_drops_incomplete_calls() {
        let mut messages = vec![
            Message::assistant_with_tool_calls(
                "",
                vec![
                    ToolCall {
                        id: "call_a".to_string(),
                        name: "a".to_string(),
                        arguments: "{}".to_string(),
                    },
                    ToolCall {
                        id: "call_b".to_string(),
                        name: "b".to_string(),
                        arguments: "{}".to_string(),
                    },
                ],
            ),
            Message::tool_result("call_b", "B"),
            Message::tool_result("call_a", "A"),
            Message::assistant_with_tool_calls(
                "正文",
                vec![ToolCall {
                    id: "call_missing".to_string(),
                    name: "missing".to_string(),
                    arguments: "{}".to_string(),
                }],
            ),
        ];

        repair_tool_history(&mut messages);

        assert_eq!(messages.len(), 4);
        assert_eq!(
            messages[0]
                .tool_calls
                .iter()
                .map(|call| call.id.as_str())
                .collect::<Vec<_>>(),
            ["call_a", "call_b"]
        );
        assert_eq!(messages[1].tool_call_id.as_deref(), Some("call_a"));
        assert_eq!(messages[2].tool_call_id.as_deref(), Some("call_b"));
        assert!(messages[3].tool_calls.is_empty());
        assert_eq!(messages[3].content, "正文");
    }
}
