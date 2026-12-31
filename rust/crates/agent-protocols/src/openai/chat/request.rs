//! 请求体构造：把对话消息映射成 OpenAI 线上格式。

use crate::join_url;
use agent_protocol::Message;
use serde_json::{Value, json};

/// `/chat/completions` 的完整地址；自定义供应商填任意 baseUrl 都走这里。
pub fn endpoint(base_url: &str) -> String {
    join_url(base_url, "chat/completions")
}

/// 提供给模型的工具定义（OpenAI function calling 的 `tools[]` 元素）。
#[derive(Debug, Clone, PartialEq)]
pub struct ToolDefinition {
    pub name: String,
    pub description: String,
    pub parameters: Value,
}

/// 组装 `/chat/completions` 的请求体（不带工具）。
pub fn build_body(
    model: &str,
    messages: &[Message],
    temperature: Option<f32>,
    max_tokens: Option<u32>,
    stream: bool,
) -> Value {
    build_body_with_tools(model, messages, temperature, max_tokens, stream, &[])
}

/// 组装 `/chat/completions` 的请求体，可带函数调用工具列表。
pub fn build_body_with_tools(
    model: &str,
    messages: &[Message],
    temperature: Option<f32>,
    max_tokens: Option<u32>,
    stream: bool,
    tools: &[ToolDefinition],
) -> Value {
    build_body_with_tools_and_reasoning(
        model,
        messages,
        temperature,
        max_tokens,
        stream,
        tools,
        true,
    )
}

/// 与 [`build_body_with_tools`] 相同；`include_reasoning` 控制是否回传助手
/// `reasoning_content`（DeepSeek 思考模式带工具时必须回传，其他兼容端点不发送）。
#[allow(clippy::too_many_arguments)]
pub fn build_body_with_tools_and_reasoning(
    model: &str,
    messages: &[Message],
    temperature: Option<f32>,
    max_tokens: Option<u32>,
    stream: bool,
    tools: &[ToolDefinition],
    include_reasoning: bool,
) -> Value {
    let messages: Vec<Value> = messages
        .iter()
        .map(|message| {
            let mut value = json!({
                "role": crate::media::input_role(message).as_str(),
                "content": crate::media::chat_content(message),
            });
            if !message.tool_calls.is_empty() {
                let calls: Vec<Value> = message
                    .tool_calls
                    .iter()
                    .map(|call| {
                        json!({
                            "id": call.id,
                            "type": "function",
                            "function": {
                                "name": call.name,
                                "arguments": call.arguments,
                            },
                        })
                    })
                    .collect();
                value["tool_calls"] = Value::Array(calls);
            }
            if let Some(tool_call_id) = &message.tool_call_id {
                value["tool_call_id"] = json!(tool_call_id);
            }
            // DeepSeek 思考模式下带工具的历史轮次必须回传 reasoning_content。
            if include_reasoning {
                if let Some(reasoning) = message.reasoning_content.as_deref() {
                    if !reasoning.is_empty() {
                        value["reasoning_content"] = json!(reasoning);
                    }
                }
            }
            value
        })
        .collect();

    let mut body = json!({
        "model": model,
        "messages": messages,
        "stream": stream,
    });
    if stream {
        // 不加这个，流式响应里不会有 token 用量
        body["stream_options"] = json!({ "include_usage": true });
    }
    if let Some(temperature) = temperature {
        body["temperature"] = json!(temperature);
    }
    if let Some(max_tokens) = max_tokens {
        body["max_tokens"] = json!(max_tokens);
    }
    if !tools.is_empty() {
        let tools_json: Vec<Value> = tools
            .iter()
            .map(|tool| {
                json!({
                    "type": "function",
                    "function": {
                        "name": tool.name,
                        "description": tool.description,
                        "parameters": tool.parameters,
                    },
                })
            })
            .collect();
        body["tools"] = Value::Array(tools_json);
        body["tool_choice"] = json!("auto");
    }
    body
}

#[cfg(test)]
mod tests {
    use super::*;
    use agent_protocol::{Role, ToolCall};

    fn messages() -> Vec<Message> {
        vec![Message::system("be brief"), Message::user("ping")]
    }

    #[test]
    fn endpoint_trims_trailing_slash() {
        assert_eq!(
            endpoint("https://gateway.example.com/v1/"),
            "https://gateway.example.com/v1/chat/completions"
        );
    }

    #[test]
    fn non_stream_body_has_messages_and_no_stream() {
        let body = build_body("gpt-4o-mini", &messages(), None, None, false);
        assert_eq!(body["model"], "gpt-4o-mini");
        assert_eq!(body["stream"], false);
        assert_eq!(body["messages"][0]["role"], "system");
        assert_eq!(body["messages"][1]["role"], Role::User.as_str());
        assert!(body.get("temperature").is_none());
        assert!(body.get("max_tokens").is_none());
        assert!(body.get("stream_options").is_none());
    }

    #[test]
    fn stream_body_sets_flag_and_optional_knobs() {
        let body = build_body("m", &messages(), Some(0.2), Some(64), true);
        assert_eq!(body["stream"], true);
        assert!((body["temperature"].as_f64().unwrap() - 0.2).abs() < 1e-5);
        assert_eq!(body["max_tokens"], 64);
        assert_eq!(body["stream_options"]["include_usage"], true);
    }

    #[test]
    fn tool_messages_and_definitions_are_serialized() {
        let messages = vec![
            Message::user("hi"),
            Message::assistant_with_tool_calls(
                "",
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
            parameters: json!({"type": "object", "properties": {"text": {"type": "string"}}}),
        }];
        let body = build_body_with_tools("m", &messages, None, None, true, &tools);
        assert_eq!(body["messages"][1]["tool_calls"][0]["id"], "call_1");
        assert_eq!(
            body["messages"][1]["tool_calls"][0]["function"]["name"],
            "echo"
        );
        assert_eq!(body["messages"][2]["role"], "tool");
        assert_eq!(body["messages"][2]["tool_call_id"], "call_1");
        assert_eq!(body["tools"][0]["type"], "function");
        assert_eq!(body["tools"][0]["function"]["name"], "echo");
        assert_eq!(body["tool_choice"], "auto");
    }

    #[test]
    fn assistant_reasoning_content_is_serialized_when_present() {
        let mut assistant = Message::assistant("答");
        assistant.reasoning_content = Some("思考过程".to_string());
        let body = build_body(
            "deepseek-flash",
            &[Message::user("问"), assistant],
            None,
            None,
            true,
        );
        assert_eq!(body["messages"][1]["reasoning_content"], "思考过程");
        let plain = build_body("deepseek-flash", &messages(), None, None, true);
        assert!(plain["messages"][1].get("reasoning_content").is_none());
    }
}
