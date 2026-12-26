//! 把通用 SSE 事件翻译成 Claude 的事件。

use super::event::ClaudeStreamEvent;
use super::types::StreamEvent;
use crate::{ProtocolError, ProtocolResult};
use agent_transport::SseEvent;

pub fn decode(event: &SseEvent) -> ProtocolResult<Option<ClaudeStreamEvent>> {
    let data = event.data.trim();
    if data.is_empty() {
        return Ok(None);
    }
    let parsed: StreamEvent = serde_json::from_str(data)
        .map_err(|error| ProtocolError::Decode(format!("claude 事件：{error}")))?;
    Ok(Some(ClaudeStreamEvent::new(parsed)))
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
    fn reads_text_delta_only() {
        let text = decode(&event(
            r#"{"type":"content_block_delta","delta":{"type":"text_delta","text":"你"}}"#,
        ))
        .unwrap()
        .unwrap();
        assert_eq!(text.text(), Some("你"));

        let input = decode(&event(
            r#"{"type":"content_block_delta","delta":{"type":"input_json_delta","partial_json":"{}"}}"#,
        ))
        .unwrap()
        .unwrap();
        assert_eq!(input.text(), None);
    }

    #[test]
    fn message_stop_finishes() {
        let stop = decode(&event(r#"{"type":"message_stop"}"#))
            .unwrap()
            .unwrap();
        assert!(stop.is_finished());
    }

    #[test]
    fn error_event_carries_message() {
        let error = decode(&event(
            r#"{"type":"error","error":{"type":"overloaded_error","message":"busy"}}"#,
        ))
        .unwrap()
        .unwrap();
        assert_eq!(error.failure().as_deref(), Some("busy"));
    }

    #[test]
    fn ping_and_unknown_events_are_ignored() {
        for raw in [
            r#"{"type":"ping"}"#,
            r#"{"type":"message_start","message":{}}"#,
        ] {
            let event = decode(&event(raw)).unwrap().unwrap();
            assert_eq!(event.text(), None);
            assert!(!event.is_finished());
        }
    }

    #[test]
    fn reads_thinking_and_tool_use_stream_events() {
        let thinking = decode(&event(
            r#"{"type":"content_block_delta","delta":{"type":"thinking_delta","thinking":"先想"}}"#,
        ))
        .unwrap()
        .unwrap();
        assert_eq!(thinking.reasoning(), Some("先想"));
        assert_eq!(thinking.text(), None);

        let start = decode(&event(
            r#"{"type":"content_block_start","index":1,"content_block":{"type":"tool_use","id":"toolu_1","name":"echo"}}"#,
        ))
        .unwrap()
        .unwrap();
        assert_eq!(start.tool_use_start(), Some(("toolu_1", "echo")));

        let delta = decode(&event(
            r#"{"type":"content_block_delta","delta":{"type":"input_json_delta","partial_json":"{\"text\":\"hi\"}"}}"#,
        ))
        .unwrap()
        .unwrap();
        assert_eq!(delta.tool_json_delta(), Some("{\"text\":\"hi\"}"));

        let stop = decode(&event(r#"{"type":"content_block_stop","index":1}"#))
            .unwrap()
            .unwrap();
        assert!(stop.is_block_stop());
    }

    #[test]
    fn reads_usage_from_start_and_delta_events() {
        let start = decode(&event(
            r#"{"type":"message_start","message":{"usage":{"input_tokens":25,"output_tokens":1,"cache_read_input_tokens":4,"cache_creation_input_tokens":2}}}"#,
        ))
        .unwrap()
        .unwrap();
        assert_eq!(
            start.usage(),
            Some(super::super::ClaudeUsage {
                input_tokens: 25,
                output_tokens: 1,
                cache_read_input_tokens: 4,
                cache_creation_input_tokens: 2,
            })
        );

        let delta = decode(&event(
            r#"{"type":"message_delta","delta":{"stop_reason":"end_turn"},"usage":{"output_tokens":15}}"#,
        ))
        .unwrap()
        .unwrap();
        assert_eq!(
            delta.usage(),
            Some(super::super::ClaudeUsage {
                input_tokens: 0,
                output_tokens: 15,
                cache_read_input_tokens: 0,
                cache_creation_input_tokens: 0,
            })
        );
        assert_eq!(delta.stop_reason(), Some("end_turn"));
    }
}
