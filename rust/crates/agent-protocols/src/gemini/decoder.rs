//! 把通用 SSE 事件翻译成 Gemini 的流式片段。

use super::event::GeminiStreamEvent;
use super::types::GenerateContentResponse;
use crate::{ProtocolError, ProtocolResult};
use agent_transport::SseEvent;

pub fn decode(event: &SseEvent) -> ProtocolResult<Option<GeminiStreamEvent>> {
    let data = event.data.trim();
    if data.is_empty() {
        return Ok(None);
    }
    let response: GenerateContentResponse = serde_json::from_str(data)
        .map_err(|error| ProtocolError::Decode(format!("gemini chunk：{error}")))?;
    Ok(Some(GeminiStreamEvent::new(response)))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn event(data: &str) -> SseEvent {
        SseEvent {
            event: None,
            data: data.to_owned(),
            id: None,
            retry: None,
        }
    }

    #[test]
    fn reads_text_of_first_part() {
        let chunk = decode(&event(
            r#"{"candidates":[{"content":{"parts":[{"text":"你好"}],"role":"model"}}]}"#,
        ))
        .unwrap()
        .unwrap();
        assert_eq!(chunk.text().as_deref(), Some("你好"));
        assert!(!chunk.is_finished());
    }

    #[test]
    fn finish_reason_marks_the_end() {
        let chunk = decode(&event(
            r#"{"candidates":[{"content":{"parts":[]},"finishReason":"STOP"}]}"#,
        ))
        .unwrap()
        .unwrap();
        assert!(chunk.is_finished());
        assert_eq!(chunk.text().as_deref(), None);
    }

    #[test]
    fn broken_json_is_a_decode_error() {
        assert!(matches!(
            decode(&event("{oops")),
            Err(ProtocolError::Decode(_))
        ));
    }

    #[test]
    fn reads_thoughts_and_function_calls() {
        let chunk = decode(&event(
            r#"{"candidates":[{"content":{"parts":[{"text":"思考","thought":true},{"text":"正文"}]}}]}"#,
        ))
        .unwrap()
        .unwrap();
        assert_eq!(chunk.text().as_deref(), Some("正文"));
        assert_eq!(chunk.reasoning().as_deref(), Some("思考"));

        let chunk = decode(&event(
            r#"{"candidates":[{"content":{"parts":[{"functionCall":{"name":"echo","args":{"text":"hi"}}}]},"finishReason":"STOP"}]}"#,
        ))
        .unwrap()
        .unwrap();
        assert_eq!(chunk.function_calls().len(), 1);
        assert_eq!(chunk.function_calls()[0].name, "echo");
        assert_eq!(chunk.function_calls()[0].arguments, "{\"text\":\"hi\"}");
        assert!(chunk.is_finished());
        assert_eq!(chunk.finish_reason(), Some("STOP"));
    }

    #[test]
    fn reads_cumulative_usage_from_a_chunk() {
        let event = decode(&event(
            r#"{"candidates":[],"usageMetadata":{"promptTokenCount":12,"candidatesTokenCount":7,"cachedContentTokenCount":3,"thoughtsTokenCount":2,"totalTokenCount":19}}"#,
        ))
        .unwrap()
        .unwrap();
        assert_eq!(
            event.usage(),
            Some(super::super::GeminiUsage {
                prompt_tokens: 12,
                completion_tokens: 7,
                cached_prompt_tokens: 3,
                reasoning_tokens: 2,
                total_tokens: 19,
            })
        );
    }
}
