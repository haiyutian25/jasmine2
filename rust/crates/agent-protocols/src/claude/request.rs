//! 请求体构造与固定请求头。
//!
//! Claude 要求 `max_tokens` 必填、system 不进 `messages`，这两点在这里处理好；
//! assistant 的 tool_calls 映射为 `tool_use` 块，连续的 tool 结果合并成一条 user 消息的
//! `tool_result` 块列表。

use crate::join_url;
use agent_protocol::{Message, Role};
use serde_json::{Value, json};

/// Anthropic 需要的固定头（`x-api-key` 由调用方按密钥填）。
pub const HEADERS: &[(&str, &str)] = &[
    ("anthropic-version", "2023-06-01"),
    ("content-type", "application/json"),
];

pub fn endpoint(base_url: &str) -> String {
    join_url(base_url, "v1/messages")
}

/// `max_tokens` 是必填项，调用方没给时用这个兜底。
pub const DEFAULT_MAX_TOKENS: u32 = 1024;

/// Claude 工具定义（`input_schema` 为该工具参数的 JSON Schema）。
#[derive(Debug, Clone, PartialEq)]
pub struct ToolDefinition {
    pub name: String,
    pub description: String,
    pub input_schema: Value,
}

pub fn build_body(
    model: &str,
    messages: &[Message],
    max_tokens: Option<u32>,
    temperature: Option<f32>,
    stream: bool,
) -> Value {
    build_body_with_tools(model, messages, max_tokens, temperature, stream, &[])
}

pub fn build_body_with_tools(
    model: &str,
    messages: &[Message],
    max_tokens: Option<u32>,
    temperature: Option<f32>,
    stream: bool,
    tools: &[ToolDefinition],
) -> Value {
    build_body_with_tools_and_reasoning(
        model,
        messages,
        max_tokens,
        temperature,
        stream,
        tools,
        false,
    )
}

/// 与 [`build_body_with_tools`] 相同，可额外把助手思考内容作为 thinking 块回传
/// （DeepSeek Anthropic 格式在带工具续轮时要求回传完整 thinking 块）。
pub fn build_body_with_tools_and_reasoning(
    model: &str,
    messages: &[Message],
    max_tokens: Option<u32>,
    temperature: Option<f32>,
    stream: bool,
    tools: &[ToolDefinition],
    include_reasoning: bool,
) -> Value {
    let mut system = String::new();
    let mut turns: Vec<Value> = Vec::new();
    let mut index = 0;
    while index < messages.len() {
        let message = &messages[index];
        match crate::media::input_role(message) {
            Role::System => {
                if !system.is_empty() {
                    system.push('\n');
                }
                system.push_str(&crate::media::text_only(message));
                index += 1;
            }
            Role::Tool => {
                // Anthropic 要求 tool_result 放在 user 消息里，连续多条合并到一个 content 数组。
                let mut blocks = Vec::new();
                while index < messages.len()
                    && crate::media::input_role(&messages[index]) == Role::Tool
                {
                    let tool = &messages[index];
                    blocks.push(json!({
                        "type": "tool_result",
                        "tool_use_id": tool.tool_call_id.clone().unwrap_or_default(),
                        "content": crate::media::claude_content(tool),
                    }));
                    index += 1;
                }
                turns.push(json!({"role": "user", "content": blocks}));
            }
            Role::Assistant => {
                let mut blocks = Vec::new();
                if include_reasoning {
                    if let Some(reasoning) = message
                        .reasoning_content
                        .as_deref()
                        .filter(|text| !text.trim().is_empty())
                    {
                        blocks.push(json!({
                            "type": "thinking",
                            "thinking": reasoning,
                            "signature": "",
                        }));
                    }
                }
                if !message.content.is_empty() {
                    blocks.push(json!({"type": "text", "text": message.content}));
                }
                for call in &message.tool_calls {
                    let input = parse_tool_input(&call.arguments);
                    blocks.push(json!({
                        "type": "tool_use",
                        "id": call.id,
                        "name": call.name,
                        "input": input,
                    }));
                }
                if blocks.is_empty() {
                    blocks.push(json!({"type": "text", "text": ""}));
                }
                turns.push(json!({"role": "assistant", "content": blocks}));
                index += 1;
            }
            Role::User => {
                turns.push(
                    json!({"role": "user", "content": crate::media::claude_content(message)}),
                );
                index += 1;
            }
        }
    }

    let mut body = json!({
        "model": model,
        "max_tokens": max_tokens.unwrap_or(DEFAULT_MAX_TOKENS),
        "messages": turns,
        "stream": stream,
    });
    if !system.is_empty() {
        body["system"] = json!(system);
    }
    if let Some(temperature) = temperature {
        body["temperature"] = json!(temperature);
    }
    if !tools.is_empty() {
        let tools_json: Vec<Value> = tools
            .iter()
            .map(|tool| {
                json!({
                    "name": tool.name,
                    "description": tool.description,
                    "input_schema": tool.input_schema,
                })
            })
            .collect();
        body["tools"] = Value::Array(tools_json);
        body["tool_choice"] = json!({"type": "auto"});
    }
    body
}

fn parse_tool_input(arguments: &str) -> Value {
    if arguments.trim().is_empty() {
        return json!({});
    }
    match serde_json::from_str::<Value>(arguments) {
        Ok(value) if value.is_object() => value,
        Ok(value) => json!({"value": value}),
        Err(_) => json!({"raw": arguments}),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use agent_protocol::ToolCall;

    #[test]
    fn endpoint_is_messages() {
        assert_eq!(
            endpoint("https://api.anthropic.com/"),
            "https://api.anthropic.com/v1/messages"
        );
    }

    #[test]
    fn body_pulls_system_out_and_defaults_max_tokens() {
        let messages = vec![Message::system("be brief"), Message::user("ping")];
        let body = build_body("claude-sonnet-4", &messages, None, Some(0.5), true);
        assert_eq!(body["system"], "be brief");
        assert_eq!(body["messages"].as_array().unwrap().len(), 1);
        assert_eq!(body["messages"][0]["role"], "user");
        assert_eq!(body["max_tokens"], DEFAULT_MAX_TOKENS);
        assert_eq!(body["stream"], true);
    }

    #[test]
    fn tool_calls_and_tool_results_are_mapped_to_claude_blocks() {
        let messages = vec![
            Message::user("hi"),
            Message::assistant_with_tool_calls(
                "调用工具",
                vec![ToolCall {
                    id: "call_1".to_string(),
                    name: "echo".to_string(),
                    arguments: "{\"text\":\"x\"}".to_string(),
                }],
            ),
            Message::tool_result("call_1", "x"),
        ];
        let tools = vec![ToolDefinition {
            name: "echo".to_string(),
            description: "echo text".to_string(),
            input_schema: json!({"type":"object","properties":{"text":{"type":"string"}}}),
        }];
        let body = build_body_with_tools("claude-sonnet-4", &messages, None, None, true, &tools);
        let assistant_blocks = body["messages"][1]["content"].as_array().unwrap();
        assert_eq!(assistant_blocks[0]["type"], "text");
        assert_eq!(assistant_blocks[1]["type"], "tool_use");
        assert_eq!(assistant_blocks[1]["id"], "call_1");
        assert_eq!(assistant_blocks[1]["name"], "echo");
        assert_eq!(assistant_blocks[1]["input"]["text"], "x");
        let tool_blocks = body["messages"][2]["content"].as_array().unwrap();
        assert_eq!(body["messages"][2]["role"], "user");
        assert_eq!(tool_blocks[0]["type"], "tool_result");
        assert_eq!(tool_blocks[0]["tool_use_id"], "call_1");
        assert_eq!(tool_blocks[0]["content"], "x");
        assert_eq!(body["tools"][0]["name"], "echo");
        assert_eq!(body["tools"][0]["input_schema"]["type"], "object");
        assert_eq!(body["tool_choice"]["type"], "auto");
    }

    #[test]
    fn consecutive_tool_results_are_merged_into_one_user_message() {
        let messages = vec![
            Message::assistant_with_tool_calls(
                "",
                vec![
                    ToolCall {
                        id: "call_1".to_string(),
                        name: "echo".to_string(),
                        arguments: "{}".to_string(),
                    },
                    ToolCall {
                        id: "call_2".to_string(),
                        name: "echo".to_string(),
                        arguments: "{}".to_string(),
                    },
                ],
            ),
            Message::tool_result("call_1", "a"),
            Message::tool_result("call_2", "b"),
        ];
        let body = build_body("claude-sonnet-4", &messages, None, None, true);
        assert_eq!(body["messages"].as_array().unwrap().len(), 2);
        let blocks = body["messages"][1]["content"].as_array().unwrap();
        assert_eq!(blocks.len(), 2);
        assert_eq!(blocks[0]["tool_use_id"], "call_1");
        assert_eq!(blocks[1]["tool_use_id"], "call_2");
    }
}
