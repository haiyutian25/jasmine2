//! 把通用 SSE 事件翻译成 Responses 的事件。
//!
//! 事件类型写在 JSON 的 `type` 字段里；未认识的事件（心跳、工具调用等）按 `Other` 忽略，
//! 这样服务端加事件也不会把整条流打断。

use super::event::ResponseStreamEvent;
use super::types::StreamEvent;
use crate::{ProtocolError, ProtocolResult};
use agent_transport::SseEvent;

pub fn decode(event: &SseEvent) -> ProtocolResult<Option<ResponseStreamEvent>> {
    let data = event.data.trim();
    if data.is_empty() || data == "[DONE]" {
        return Ok(None);
    }
    let parsed: StreamEvent = serde_json::from_str(data)
        .map_err(|error| ProtocolError::Decode(format!("responses 事件：{error}")))?;
    Ok(Some(ResponseStreamEvent::new(parsed)))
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
    fn reads_text_delta() {
        let decoded = decode(&event(
            r#"{"type":"response.output_text.delta","delta":"你好"}"#,
        ))
        .unwrap()
        .unwrap();
        assert_eq!(decoded.text(), Some("你好"));
        assert_eq!(decoded.reasoning(), None);
        assert!(!decoded.is_completed());
    }

    #[test]
    fn reasoning_delta_stays_separate_from_text() {
        let decoded = decode(&event(
            r#"{"type":"response.reasoning_text.delta","content_index":0,"delta":"先想"}"#,
        ))
        .unwrap()
        .unwrap();
        assert_eq!(decoded.text(), None);
        assert_eq!(decoded.reasoning(), Some("先想"));
    }

    #[test]
    fn completed_event_ends_the_stream() {
        let decoded = decode(&event(r#"{"type":"response.completed","response":{}}"#))
            .unwrap()
            .unwrap();
        assert!(decoded.is_completed());
        assert!(!decoded.is_incomplete());
        assert_eq!(decoded.text(), None);
    }

    #[test]
    fn incomplete_event_is_not_a_completion_and_not_a_failure() {
        let decoded = decode(&event(
            r#"{"type":"response.incomplete","response":{"status":"incomplete"}}"#,
        ))
        .unwrap()
        .unwrap();
        assert!(decoded.is_incomplete());
        assert!(!decoded.is_completed());
        assert_eq!(decoded.failure(), None);
    }

    #[test]
    fn failed_event_carries_message() {
        let decoded = decode(&event(r#"{"type":"response.failed","message":"boom"}"#))
            .unwrap()
            .unwrap();
        assert_eq!(decoded.failure().as_deref(), Some("boom"));
    }

    #[test]
    fn unknown_events_are_ignored_not_fatal() {
        let decoded = decode(&event(r#"{"type":"response.output_item.added","item":{}}"#))
            .unwrap()
            .unwrap();
        assert_eq!(decoded.text(), None);
        assert!(!decoded.is_completed());
        assert_eq!(decoded.failure(), None);
    }

    #[test]
    fn broken_json_is_a_decode_error() {
        assert!(matches!(
            decode(&event("{oops")),
            Err(ProtocolError::Decode(_))
        ));
    }
}
