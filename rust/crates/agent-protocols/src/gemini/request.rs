//! 请求体构造与端点拼接。
//!
//! Gemini 把模型名写在路径里（`models/{model}:generateContent`），密钥走查询参数；
//! 工具定义使用 `functionDeclarations`，schema 类型需转为大写；
//! assistant 工具调用映射为 `functionCall`，工具结果映射为 `functionResponse`。

use crate::join_url;
use agent_protocol::{MediaPart, Message, Role};
use serde_json::{Value, json};
use std::borrow::Cow;
use std::collections::HashMap;

/// 生成请求路径。
///
/// `stream = true` 时用 `streamGenerateContent` 并加 `alt=sse`，
/// 否则返回的是一整段 JSON 数组，不是 SSE。
pub fn endpoint(base_url: &str, model: &str, stream: bool) -> String {
    let method = if stream {
        "streamGenerateContent"
    } else {
        "generateContent"
    };
    let path = format!("models/{model}:{method}");
    let url = join_url(base_url, &path);
    if stream {
        format!("{url}?alt=sse")
    } else {
        url
    }
}

/// Gemini 工具定义。
#[derive(Debug, Clone, PartialEq)]
pub struct ToolDefinition {
    pub name: String,
    pub description: String,
    pub parameters: Value,
}

pub fn build_body(
    messages: &[Message],
    temperature: Option<f32>,
    max_tokens: Option<u32>,
) -> Value {
    build_body_with_tools(messages, temperature, max_tokens, &[])
}

/// 组装请求体：system 单独成段，工具调用/结果映射到 model/user contents。
pub fn build_body_with_tools(
    messages: &[Message],
    temperature: Option<f32>,
    max_tokens: Option<u32>,
    tools: &[ToolDefinition],
) -> Value {
    let mut system = String::new();
    let mut contents: Vec<Value> = Vec::new();
    let mut tool_names: HashMap<String, String> = HashMap::new();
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
            Role::Assistant => {
                let mut parts = Vec::new();
                if !message.content.is_empty() {
                    parts.push(json!({"text": message.content}));
                }
                for call in &message.tool_calls {
                    tool_names.insert(call.id.clone(), call.name.clone());
                    parts.push(json!({
                        "functionCall": {
                            "name": call.name,
                            "args": parse_tool_args(&call.arguments),
                        }
                    }));
                }
                if parts.is_empty() {
                    parts.push(json!({"text": ""}));
                }
                push_content(&mut contents, "model", parts);
                index += 1;
            }
            Role::Tool => {
                let mut parts = Vec::new();
                while index < messages.len()
                    && crate::media::input_role(&messages[index]) == Role::Tool
                {
                    let tool = &messages[index];
                    let call_id = tool.tool_call_id.clone().unwrap_or_default();
                    let name = tool_names
                        .get(&call_id)
                        .cloned()
                        .unwrap_or_else(|| call_id.clone());
                    // FunctionResponsePart only supports binary/file payloads.
                    // Keep textual fragments in the function response itself.
                    let mut content = Cow::Borrowed(tool.content.as_str());
                    let mut attachments = Vec::new();
                    for part in &tool.media {
                        if let MediaPart::Text { text } = part {
                            if !content.is_empty() {
                                content.to_mut().push('\n');
                            }
                            content.to_mut().push_str(text);
                        } else {
                            attachments.push(crate::media::gemini_part(part));
                        }
                    }
                    let mut response = json!({
                        "name": name,
                        "response": parse_tool_response(&content),
                    });
                    if !attachments.is_empty() {
                        response["parts"] = Value::Array(attachments);
                    }
                    parts.push(json!({"functionResponse": response}));
                    index += 1;
                }
                push_content(&mut contents, "user", parts);
            }
            Role::User => {
                let mut parts = Vec::new();
                let text = crate::media::input_text(message);
                if !text.is_empty() || message.media.is_empty() {
                    parts.push(json!({"text": text}));
                }
                parts.extend(message.media.iter().map(crate::media::gemini_part));
                push_content(&mut contents, "user", parts);
                index += 1;
            }
        }
    }

    let mut body = json!({ "contents": contents });
    if !system.is_empty() {
        body["systemInstruction"] = json!({"parts": [{"text": system}]});
    }
    let mut generation = json!({});
    if let Some(temperature) = temperature {
        generation["temperature"] = json!(temperature);
    }
    if let Some(max_tokens) = max_tokens {
        generation["maxOutputTokens"] = json!(max_tokens);
    }
    if generation
        .as_object()
        .is_some_and(|object| !object.is_empty())
    {
        body["generationConfig"] = generation;
    }
    if !tools.is_empty() {
        let declarations: Vec<Value> = tools
            .iter()
            .map(|tool| {
                json!({
                    "name": tool.name,
                    "description": tool.description,
                    "parameters": gemini_schema(&tool.parameters),
                })
            })
            .collect();
        body["tools"] = json!([{ "functionDeclarations": declarations }]);
        body["toolConfig"] = json!({"functionCallingConfig": {"mode": "AUTO"}});
    }
    body
}

fn push_content(contents: &mut Vec<Value>, role: &str, parts: Vec<Value>) {
    if parts.is_empty() {
        return;
    }
    if let Some(last) = contents.last_mut() {
        if last.get("role").and_then(Value::as_str) == Some(role) {
            if let Some(existing) = last.get_mut("parts").and_then(Value::as_array_mut) {
                existing.extend(parts);
                return;
            }
        }
    }
    contents.push(json!({"role": role, "parts": parts}));
}

fn parse_tool_args(arguments: &str) -> Value {
    if arguments.trim().is_empty() {
        return json!({});
    }
    match serde_json::from_str::<Value>(arguments) {
        Ok(value) if value.is_object() => value,
        Ok(value) => json!({"value": value}),
        Err(_) => json!({"raw": arguments}),
    }
}

fn parse_tool_response(content: &str) -> Value {
    match serde_json::from_str::<Value>(content) {
        Ok(value) if value.is_object() => value,
        _ => json!({"content": content}),
    }
}

/// Gemini `Schema` 的 `type` 需大写，并去掉不支持的 JSON Schema 关键字。
fn gemini_schema(schema: &Value) -> Value {
    let Some(object) = schema.as_object() else {
        return schema.clone();
    };
    let mut out = serde_json::Map::new();
    for (key, value) in object {
        match key.as_str() {
            "type" => {
                if let Some(kind) = value.as_str() {
                    out.insert("type".to_string(), json!(kind.to_ascii_uppercase()));
                }
            }
            "properties" => {
                if let Some(properties) = value.as_object() {
                    let converted: serde_json::Map<String, Value> = properties
                        .iter()
                        .map(|(name, property)| (name.clone(), gemini_schema(property)))
                        .collect();
                    out.insert("properties".to_string(), Value::Object(converted));
                }
            }
            "items" => {
                out.insert("items".to_string(), gemini_schema(value));
            }
            "additionalProperties" | "$schema" | "title" => {}
            _ => {
                out.insert(key.clone(), value.clone());
            }
        }
    }
    Value::Object(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use agent_protocol::ToolCall;

    #[test]
    fn endpoint_switches_on_streaming() {
        assert_eq!(
            endpoint(
                "https://generativelanguage.googleapis.com/v1beta",
                "gemini-2.0-flash",
                false
            ),
            "https://generativelanguage.googleapis.com/v1beta/models/gemini-2.0-flash:generateContent"
        );
        assert_eq!(
            endpoint(
                "https://generativelanguage.googleapis.com/v1beta/",
                "gemini-2.0-flash",
                true
            ),
            "https://generativelanguage.googleapis.com/v1beta/models/gemini-2.0-flash:streamGenerateContent?alt=sse"
        );
    }

    #[test]
    fn body_maps_roles_and_system_prompt() {
        let messages = vec![
            Message::system("be brief"),
            Message::user("ping"),
            Message::assistant("pong"),
        ];
        let body = build_body(&messages, Some(0.4), Some(128));
        assert_eq!(body["systemInstruction"]["parts"][0]["text"], "be brief");
        assert_eq!(body["contents"][0]["role"], "user");
        assert_eq!(body["contents"][1]["role"], "model");
        assert_eq!(body["generationConfig"]["maxOutputTokens"], 128);
    }

    #[test]
    fn tool_calls_results_and_declarations_are_serialized() {
        let messages = vec![
            Message::user("hi"),
            Message::assistant_with_tool_calls(
                "",
                vec![
                    ToolCall {
                        id: "call_1".to_string(),
                        name: "echo".to_string(),
                        arguments: "{\"text\":\"x\"}".to_string(),
                    },
                    ToolCall {
                        id: "call_2".to_string(),
                        name: "echo".to_string(),
                        arguments: "{\"text\":\"y\"}".to_string(),
                    },
                ],
            ),
            Message::tool_result("call_1", "x"),
            Message::tool_result("call_2", "y"),
        ];
        let tools = vec![ToolDefinition {
            name: "echo".to_string(),
            description: "echo text".to_string(),
            parameters: json!({
                "type": "object",
                "properties": {"text": {"type": "string"}},
                "required": ["text"],
                "additionalProperties": false
            }),
        }];
        let body = build_body_with_tools(&messages, None, None, &tools);
        let model_parts = body["contents"][1]["parts"].as_array().unwrap();
        assert_eq!(body["contents"][1]["role"], "model");
        assert_eq!(model_parts[0]["functionCall"]["name"], "echo");
        assert_eq!(model_parts[0]["functionCall"]["args"]["text"], "x");
        // 连续两个工具结果合并进同一条 user content。
        let contents = body["contents"].as_array().unwrap();
        assert_eq!(contents.len(), 3);
        assert_eq!(contents[2]["role"], "user");
        let result_parts = contents[2]["parts"].as_array().unwrap();
        assert_eq!(result_parts.len(), 2);
        assert_eq!(result_parts[0]["functionResponse"]["name"], "echo");
        assert_eq!(
            result_parts[0]["functionResponse"]["response"]["content"],
            "x"
        );
        assert_eq!(
            body["tools"][0]["functionDeclarations"][0]["parameters"]["type"],
            "OBJECT"
        );
        assert!(
            body["tools"][0]["functionDeclarations"][0]["parameters"]
                .get("additionalProperties")
                .is_none()
        );
        assert_eq!(body["toolConfig"]["functionCallingConfig"]["mode"], "AUTO");
    }
}
