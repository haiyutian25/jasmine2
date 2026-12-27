//! SSE：通用 Server-Sent Events 解析。
//!
//! 这一层只认传输协议，不知道 OpenAI / Gemini / Claude 的任何事件名。

mod event;
mod parser;

pub use event::SseEvent;
pub use parser::SseParser;

use crate::{TransportError, TransportResult};
use bytes::Bytes;
use futures_util::{Stream, StreamExt, stream};
use std::collections::VecDeque;
use std::pin::Pin;

/// 已解析的 SSE 事件流，传输失败或事件超限时返回错误。
pub type EventStream = Pin<Box<dyn Stream<Item = TransportResult<SseEvent>> + Send>>;

/// 把字节流（例如 `reqwest::Response::bytes_stream()`）变成事件流。
///
/// 内部按块喂给 [`SseParser`]，凑齐一个事件就立刻吐出，不做整段缓冲。
pub fn decode<S>(bytes: S) -> EventStream
where
    S: Stream<Item = reqwest::Result<Bytes>> + Send + 'static,
{
    let state = (Box::pin(bytes), SseParser::new(), VecDeque::new());
    Box::pin(stream::unfold(
        state,
        |(mut bytes, mut parser, mut queue): (Pin<Box<S>>, SseParser, VecDeque<SseEvent>)| async move {
            loop {
                if let Some(event) = queue.pop_front() {
                    return Some((Ok(event), (bytes, parser, queue)));
                }
                match bytes.next().await {
                    Some(Ok(chunk)) => match parser.try_push(&chunk) {
                        Ok(events) => queue.extend(events),
                        Err(error) => return Some((Err(error), (bytes, parser, queue))),
                    },
                    Some(Err(error)) => {
                        return Some((Err(TransportError::Network(error)), (bytes, parser, queue)));
                    }
                    None => {
                        parser.finish();
                        return None;
                    }
                }
            }
        },
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use futures_util::stream;

    #[tokio::test]
    async fn decodes_split_chunks_into_events() {
        let chunks: Vec<reqwest::Result<Bytes>> = vec![
            Ok(Bytes::from_static(b"event: a\ndata: 1")),
            Ok(Bytes::from_static(b"\n\ndata: 2\n\n")),
        ];
        let events: Vec<_> = decode(stream::iter(chunks)).collect().await;
        assert_eq!(events.len(), 2);
        assert_eq!(events[0].as_ref().unwrap().event.as_deref(), Some("a"));
        assert_eq!(events[0].as_ref().unwrap().data, "1");
        assert_eq!(events[1].as_ref().unwrap().data, "2");
    }
}
