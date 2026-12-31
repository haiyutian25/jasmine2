//! 请求体构造：Responses API 用 `input` 承载对话、`instructions` 承载系统提示词，
//! 和 Chat 的 `messages` 不同；工具定义与函数调用回灌也各自是独立条目。

use crate::join_url;
use agent_protocol::{ContextKind, Message, Role};
use serde_json::{Value, json};

/// `/responses` 的完整地址。
pub fn endpoint(base_url: &str) -> String {
    join_url(base_url, "responses")
}

/// 提供给模型的工具定义（Responses `tools[]` 元素：function 字段在顶层）。
#[derive(Debug, Clone, PartialEq)]
pub struct ToolDefinition {
    pub name: String,
    pub description: String,
    pub parameters: Value,
}

/// 组装 `/responses` 的请求体（不带工具）。
pub fn build_body(
    model: &str,
    messages: &[Message],
    temperature: Option<f32>,
    max_output_tokens: Option<u32>,
    stream: bool,
) -> Value {
    build_body_with_tools(model, messages, temperature, max_output_tokens, stream, &[])
}

/// 组装 `/responses` 的请求体，支持工具定义、函数调用与工具结果回灌：
/// - system 消息合并为顶层 `instructions`；
/// - user/assistant 文本消息写入 `input`（`{role, content}`）；
/// - assistant 的 `tool_calls` 写成 `function_call` 条目；
/// - tool 消息写成 `function_call_output` 条目（`call_id` 对应 `tool_call_id`）；
/// - `tools[]` 顶层含 `type/name/description/parameters`，并附 `tool_choice: "auto"`。
pub fn build_body_with_tools(
    model: &str,
    messages: &[Message],
    temperature: Option<f32>,
    max_output_tokens: Option<u32>,
    stream: bool,
    tools: &[ToolDefinition],
) -> Value {
    let mut instructions: Vec<&str> = Vec::new();
    let mut input: Vec<Value> = Vec::new();
    for message in messages {
        match message.role {
            // Context reconstructed at a specific position must stay there.
            // Only the host may provide developer input. Never promote user text.
            Role::System if message.context.kind != ContextKind::Ordinary => {
                input.push(json!({
                    "type":"message",
                    "role":"developer",
                    "content":crate::media::responses_content(message),
                }));
            }
            Role::System => {
                let text = message.content.trim();
                if !text.is_empty() {
                    instructions.push(text);
                }
            }
            Role::User => {
                input.push(json!({
                    "role":"user",
                    "content":crate::media::responses_content(message),
                }));
            }
            Role::Assistant => {
                if !message.content.is_empty() {
                    input.push(json!({
                        "role": "assistant",
                        "content": message.content,
                    }));
                }
                for call in &message.tool_calls {
                    input.push(json!({
                        "type": "function_call",
                        "call_id": call.id,
                        "name": call.name,
                        "arguments": call.arguments,
                    }));
                }
            }
            Role::Tool if message.is_standalone_tool_output() => {
                input.push(json!({
                    "type": "function_call_output",
                    "name": message.context.key,
                    "output": crate::media::responses_content(message),
                }));
            }
            Role::Tool => {
                input.push(json!({
                    "type": "function_call_output",
                    "call_id": message.tool_call_id.clone().unwrap_or_default(),
                    "output": crate::media::responses_content(message),
                }));
            }
        }
    }

    let mut body = json!({
        "model": model,
        "input": input,
        "stream": stream,
    });
    if !instructions.is_empty() {
        body["instructions"] = json!(instructions.join("\n\n"));
    }
    if let Some(temperature) = temperature {
        body["temperature"] = json!(temperature);
    }
    if let Some(max_output_tokens) = max_output_tokens {
        body["max_output_tokens"] = json!(max_output_tokens);
    }
    if !tools.is_empty() {
        let tools_json: Vec<Value> = tools
            .iter()
            .map(|tool| {
                json!({
                    "type": "function",
                    "name": tool.name,
                    "description": tool.description,
                    "parameters": tool.parameters,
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
    use agent_protocol::ToolCall;

    fn messages() -> Vec<Message> {
        vec![Message::system("be brief"), Message::user("ping")]
    }

    #[test]
    fn endpoint_trims_trailing_slash() {
        assert_eq!(
            endpoint("https://gateway.example.com/v1/"),
            "https://gateway.example.com/v1/responses"
        );
    }

    #[test]
    fn uses_instructions_input_and_max_output_tokens() {
        let body = build_body("gpt-4.1", &messages(), Some(0.3), Some(512), true);
        assert_eq!(body["model"], "gpt-4.1");
        assert_eq!(body["stream"], true);
        // system 消息进入 instructions，input 里只保留对话消息。
        assert_eq!(body["instructions"], "be brief");
        assert_eq!(body["input"][0]["role"], "user");
        assert_eq!(body["input"][0]["content"], "ping");
        assert_eq!(body["input"].as_array().unwrap().len(), 1);
        assert_eq!(body["max_output_tokens"], 512);
        assert!((body["temperature"].as_f64().unwrap() - 0.3).abs() < 1e-5);
        // Responses 不用 messages / max_tokens / stream_options 这些字段
        assert!(body.get("messages").is_none());
        assert!(body.get("max_tokens").is_none());
        assert!(body.get("stream_options").is_none());
    }

    #[test]
    fn serializes_tool_definitions_calls_and_outputs() {
        let mut assistant = Message::assistant_with_tool_calls(
            "",
            vec![ToolCall {
                id: "call_1".to_string(),
                name: "echo".to_string(),
                arguments: "{\"text\":\"x\"}".to_string(),
            }],
        );
        assistant.reasoning_content = Some("思考".to_string());
        let conversation = vec![
            Message::system("sys"),
            Message::user("hi"),
            assistant,
            Message::tool_result("call_1", "x"),
        ];
        let tools = vec![ToolDefinition {
            name: "echo".to_string(),
            description: "echo text".to_string(),
            parameters: json!({"type": "object", "properties": {"text": {"type": "string"}}}),
        }];
        let body = build_body_with_tools("gpt-4.1", &conversation, None, None, true, &tools);
        assert_eq!(body["input"][0]["role"], "user");
        // 函数调用是独立 input 条目；不回传 reasoning_content 字段。
        assert_eq!(body["input"][1]["type"], "function_call");
        assert_eq!(body["input"][1]["call_id"], "call_1");
        assert_eq!(body["input"][1]["name"], "echo");
        assert_eq!(body["input"][1]["arguments"], "{\"text\":\"x\"}");
        assert!(body["input"][1].get("reasoning_content").is_none());
        // 工具结果条目
        assert_eq!(body["input"][2]["type"], "function_call_output");
        assert_eq!(body["input"][2]["call_id"], "call_1");
        assert_eq!(body["input"][2]["output"], "x");
        // Responses 的 function 工具字段在顶层
        assert_eq!(body["tools"][0]["type"], "function");
        assert_eq!(body["tools"][0]["name"], "echo");
        assert_eq!(body["tools"][0]["description"], "echo text");
        assert_eq!(body["tool_choice"], "auto");
        assert!(body["tools"][0].get("function").is_none());
    }

    #[test]
    fn retained_developer_and_named_outputs_keep_their_input_positions() {
        let mut developer = Message::system("rules");
        developer.context.kind = ContextKind::Developer;
        let mut user = Message::user("follow up");
        user.context.kind = ContextKind::Initial;
        let messages = [
            Message::system("base"),
            Message::user("question"),
            developer,
            Message::standalone_tool_output("diagnostic", "result"),
            user,
        ];
        let body = build_body("m", &messages, None, None, true);
        assert_eq!(body["instructions"], "base");
        assert_eq!(
            body["input"],
            json!([
                {"role":"user","content":"question"},
                {"type":"message","role":"developer","content":"rules"},
                {"type":"function_call_output","name":"diagnostic","output":"result"},
                {"role":"user","content":"follow up"}
            ])
        );
    }

    #[test]
    fn assistant_text_and_tool_calls_are_both_kept_in_order() {
        let assistant = Message::assistant_with_tool_calls(
            "先查一下",
            vec![ToolCall {
                id: "call_9".to_string(),
                name: "echo".to_string(),
                arguments: "{}".to_string(),
            }],
        );
        let body = build_body("m", &[Message::user("q"), assistant], None, None, true);
        assert_eq!(body["input"][1]["role"], "assistant");
        assert_eq!(body["input"][1]["content"], "先查一下");
        assert_eq!(body["input"][2]["type"], "function_call");
        assert_eq!(body["input"][2]["call_id"], "call_9");
    }

    #[test]
    fn empty_messages_produce_empty_input_without_instructions() {
        let body = build_body("m", &[], None, None, false);
        assert_eq!(body["input"], json!([]));
        assert!(body.get("instructions").is_none());
        assert_eq!(body["stream"], false);
    }
}
