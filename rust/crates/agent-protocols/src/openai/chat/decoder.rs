//! 把通用 SSE 事件翻译成 Chat Completions 的 chunk。
//!
//! `data: [DONE]` 是 OpenAI 自己的结束标记，属于协议层，不该由 transport 处理。

use super::event::ChatStreamChunk;
use super::types::StreamChunk;
use crate::{ProtocolError, ProtocolResult};
use agent_transport::SseEvent;

/// 解析一条 SSE 事件。
///
/// 返回 `Ok(None)` 表示这条事件不携带内容（例如 `[DONE]` 或空 data）。
pub fn decode(event: &SseEvent) -> ProtocolResult<Option<ChatStreamChunk>> {
    let data = event.data.trim();
    if data.is_empty() || data == "[DONE]" {
        return Ok(None);
    }
    let chunk: StreamChunk = serde_json::from_str(data)
        .map_err(|error| ProtocolError::Decode(format!("chat.completions chunk：{error}")))?;
    Ok(Some(ChatStreamChunk::new(chunk)))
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
    fn reads_delta_text() {
        let chunk = decode(&event(r#"{"choices":[{"delta":{"content":"你"}}]}"#))
            .unwrap()
            .unwrap();
        assert_eq!(chunk.text(), Some("你"));
        assert!(!chunk.is_finished());
    }

    #[test]
    fn role_only_chunk_has_no_text() {
        let chunk = decode(&event(r#"{"choices":[{"delta":{"role":"assistant"}}]}"#))
            .unwrap()
            .unwrap();
        assert_eq!(chunk.text(), None);
        assert_eq!(chunk.reasoning(), None);
    }

    #[test]
    fn reasoning_delta_stays_separate_from_text() {
        let chunk = decode(&event(
            r#"{"choices":[{"delta":{"content":null,"reasoning_content":"先想"}}]}"#,
        ))
        .unwrap()
        .unwrap();
        assert_eq!(chunk.text(), None);
        assert_eq!(chunk.reasoning(), Some("先想"));
    }

    #[test]
    fn finish_reason_marks_the_end() {
        let chunk = decode(&event(
            r#"{"choices":[{"delta":{},"finish_reason":"stop"}]}"#,
        ))
        .unwrap()
        .unwrap();
        assert!(chunk.is_finished());
        assert_eq!(chunk.finish_reason(), Some("stop"));
        assert!(!chunk.is_truncated());
    }

    #[test]
    fn length_finish_reason_means_truncated() {
        let chunk = decode(&event(
            r#"{"choices":[{"delta":{},"finish_reason":"length"}]}"#,
        ))
        .unwrap()
        .unwrap();
        assert!(chunk.is_finished());
        assert!(chunk.is_truncated(), "length 必须被识别为截断");
    }

    #[test]
    fn done_marker_and_blank_data_are_ignored() {
        assert!(decode(&event("[DONE]")).unwrap().is_none());
        assert!(decode(&event("  ")).unwrap().is_none());
    }

    #[test]
    fn broken_json_is_a_decode_error() {
        assert!(matches!(
            decode(&event("{not json")),
            Err(ProtocolError::Decode(_))
        ));
    }

    #[test]
    fn reads_usage_from_the_final_chunk() {
        let chunk = decode(&event(
            r#"{"choices":[],"usage":{"prompt_tokens":31,"completion_tokens":36,"prompt_tokens_details":{"cached_tokens":5},"completion_tokens_details":{"reasoning_tokens":9}}}"#,
        ))
        .unwrap()
        .unwrap();
        assert_eq!(
            chunk.usage(),
            Some(super::super::ChatUsage {
                prompt_tokens: 31,
                completion_tokens: 36,
                cached_prompt_tokens: 5,
                reasoning_tokens: 9,
            })
        );
    }
}
