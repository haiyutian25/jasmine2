//! 请求体构造：Responses API 用 `input` 承载对话，和 Chat 的 `messages` 不同。

use agent_protocol::Message;
use serde_json::{json, Value};

/// 组装 `/responses` 的请求体。
pub fn build_body(
    model: &str,
    messages: &[Message],
    temperature: Option<f32>,
    max_output_tokens: Option<u32>,
    stream: bool,
) -> Value {
    let input: Vec<Value> = messages
        .iter()
        .map(|message| {
            json!({
                "role": message.role.as_str(),
                "content": message.content,
            })
        })
        .collect();

    let mut body = json!({
        "model": model,
        "input": input,
        "stream": stream,
    });
    if let Some(temperature) = temperature {
        body["temperature"] = json!(temperature);
    }
    if let Some(max_output_tokens) = max_output_tokens {
        body["max_output_tokens"] = json!(max_output_tokens);
    }
    body
}

#[cfg(test)]
mod tests {
    use super::*;

    fn messages() -> Vec<Message> {
        vec![Message::system("be brief"), Message::user("ping")]
    }

    #[test]
    fn uses_input_and_max_output_tokens() {
        let body = build_body("gpt-4.1", &messages(), Some(0.3), Some(512), true);
        assert_eq!(body["model"], "gpt-4.1");
        assert_eq!(body["stream"], true);
        assert_eq!(body["input"][0]["role"], "system");
        assert_eq!(body["input"][1]["content"], "ping");
        assert_eq!(body["max_output_tokens"], 512);
        // Responses 不用 messages / max_tokens 这两个字段
        assert!(body.get("messages").is_none());
        assert!(body.get("max_tokens").is_none());
    }
}
