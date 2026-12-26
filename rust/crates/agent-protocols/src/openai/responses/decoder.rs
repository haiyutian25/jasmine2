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

    #[test]
    fn reasoning_summary_delta_is_treated_as_reasoning() {
        let decoded = decode(&event(
            r#"{"type":"response.reasoning_summary_text.delta","delta":"摘要"}"#,
        ))
        .unwrap()
        .unwrap();
        assert_eq!(decoded.reasoning(), Some("摘要"));
        assert_eq!(decoded.text(), None);
    }

    #[test]
    fn function_call_stream_events_are_exposed() {
        let added = decode(&event(
            r#"{"type":"response.output_item.added","item":{"type":"function_call","id":"fc_1","call_id":"call_1","name":"echo","arguments":""}}"#,
        ))
        .unwrap()
        .unwrap();
        let call = added.function_call_item().unwrap();
        assert_eq!(call.item_id.as_deref(), Some("fc_1"));
        assert_eq!(call.call_id.as_deref(), Some("call_1"));
        assert_eq!(call.name, "echo");

        let delta = decode(&event(
            r#"{"type":"response.function_call_arguments.delta","item_id":"fc_1","delta":"{\"text\":"}"#,
        ))
        .unwrap()
        .unwrap();
        assert_eq!(
            delta.function_call_arguments_delta(),
            Some(("fc_1", "{\"text\":"))
        );

        let done = decode(&event(
            r#"{"type":"response.function_call_arguments.done","item_id":"fc_1","arguments":"{\"text\":\"x\"}"}"#,
        ))
        .unwrap()
        .unwrap();
        assert_eq!(
            done.function_call_arguments_done(),
            Some(("fc_1", "{\"text\":\"x\"}"))
        );

        let item_done = decode(&event(
            r#"{"type":"response.output_item.done","item":{"type":"function_call","id":"fc_1","call_id":"call_1","name":"echo","arguments":"{\"text\":\"x\"}"}}"#,
        ))
        .unwrap()
        .unwrap();
        let call = item_done.function_call_item().unwrap();
        assert_eq!(call.arguments, "{\"text\":\"x\"}");
    }

    #[test]
    fn completed_event_exposes_usage_output_calls_and_text() {
        let decoded = decode(&event(
            r#"{
                "type":"response.completed",
                "response":{
                    "status":"completed",
                    "output":[
                        {"type":"reasoning","id":"rs_1","summary":[]},
                        {"type":"message","id":"msg_1","role":"assistant","content":[{"type":"output_text","text":"你好"}]},
                        {"type":"function_call","id":"fc_1","call_id":"call_1","name":"echo","arguments":"{\"text\":\"hi\"}"}
                    ],
                    "usage":{
                        "input_tokens":120,
                        "output_tokens":30,
                        "input_tokens_details":{"cached_tokens":40},
                        "output_tokens_details":{"reasoning_tokens":9}
                    }
                }
            }"#,
        ))
        .unwrap()
        .unwrap();
        assert!(decoded.is_completed());
        assert_eq!(decoded.text(), None, "completed 不带增量文本");
        let usage = decoded.usage().unwrap();
        assert_eq!(usage.prompt_tokens, 120);
        assert_eq!(usage.completion_tokens, 30);
        assert_eq!(usage.cached_prompt_tokens, 40);
        assert_eq!(usage.reasoning_tokens, 9);
        assert_eq!(decoded.terminal_text().as_deref(), Some("你好"));
        let calls = decoded.terminal_function_calls();
        assert_eq!(calls.len(), 1);
        assert_eq!(calls[0].call_id.as_deref(), Some("call_1"));
        assert_eq!(calls[0].name, "echo");
        assert_eq!(calls[0].arguments, "{\"text\":\"hi\"}");
    }

    #[test]
    fn incomplete_event_exposes_reason_and_usage() {
        let decoded = decode(&event(
            r#"{
                "type":"response.incomplete",
                "response":{
                    "status":"incomplete",
                    "incomplete_details":{"reason":"max_output_tokens"},
                    "output":[],
                    "usage":{"input_tokens":50,"output_tokens":16}
                }
            }"#,
        ))
        .unwrap()
        .unwrap();
        assert!(decoded.is_incomplete());
        assert_eq!(decoded.incomplete_reason(), Some("max_output_tokens"));
        let usage = decoded.usage().unwrap();
        assert_eq!(usage.prompt_tokens, 50);
        assert_eq!(usage.completion_tokens, 16);
        assert_eq!(usage.cached_prompt_tokens, 0);
    }

    #[test]
    fn failed_event_reads_nested_error_code_and_message() {
        let decoded = decode(&event(
            r#"{"type":"response.failed","response":{"status":"failed","error":{"code":"context_length_exceeded","message":"too long"}}}"#,
        ))
        .unwrap()
        .unwrap();
        assert_eq!(decoded.failure().as_deref(), Some("too long"));
        assert_eq!(
            decoded.failure_code().as_deref(),
            Some("context_length_exceeded")
        );
        assert_eq!(decoded.terminal_function_calls().len(), 0);

        let error = decode(&event(
            r#"{"type":"error","code":"rate_limit_exceeded","message":"slow down"}"#,
        ))
        .unwrap()
        .unwrap();
        assert_eq!(error.failure().as_deref(), Some("slow down"));
        assert_eq!(error.failure_code().as_deref(), Some("rate_limit_exceeded"));
    }

    #[test]
    fn terminal_refusal_is_exposed() {
        let decoded = decode(&event(
            r#"{
                "type":"response.completed",
                "response":{
                    "status":"completed",
                    "output":[
                        {"type":"message","id":"msg_1","content":[{"type":"refusal","refusal":"不能回答"}]}
                    ]
                }
            }"#,
        ))
        .unwrap()
        .unwrap();
        assert_eq!(decoded.terminal_refusal().as_deref(), Some("不能回答"));
        assert_eq!(decoded.terminal_text().as_deref(), Some(""));
    }
}
