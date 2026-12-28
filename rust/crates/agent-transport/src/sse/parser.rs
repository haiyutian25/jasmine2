//! 字节流上的增量 SSE 解析。
//!
//! 只处理通用协议：事件边界、多行 `data`、注释行、`id`/`retry`。
//! 不关心 data 里是 JSON 还是别的——那是 Provider 协议层的事。

use super::event::SseEvent;

/// 增量解析器：把任意切分的字节块喂进来，吐出一个或多个完整事件。
///
/// 关键点：
/// - 行只在遇到 `\n` 时才处理，所以跨 chunk 被截断的 UTF-8 序列不会被误读；
/// - `\r\n` 结尾的行会去掉 `\r`；
/// - 空行表示一次事件派发；
/// - `:` 开头是注释，整行忽略（心跳常用）。
#[derive(Debug, Default)]
pub struct SseParser {
    /// 尚未组成一行的字节。
    buf: Vec<u8>,
    /// 正在累积的事件。
    pending: Pending,
}

#[derive(Debug, Default)]
struct Pending {
    data: String,
    has_data: bool,
    event: Option<String>,
    id: Option<String>,
    retry: Option<u64>,
}

impl Pending {
    fn is_empty(&self) -> bool {
        !self.has_data && self.event.is_none() && self.id.is_none() && self.retry.is_none()
    }

    fn take(&mut self) -> SseEvent {
        SseEvent {
            event: self.event.take(),
            data: std::mem::take(&mut self.data),
            id: self.id.take(),
            retry: self.retry.take(),
        }
    }

    fn reset(&mut self) {
        self.data.clear();
        self.has_data = false;
        self.event = None;
        self.id = None;
        self.retry = None;
    }
}

impl SseParser {
    pub fn new() -> Self {
        Self::default()
    }

    /// 只搜索新到的字节，不重复扫描分块长行。
    pub fn push(&mut self, chunk: &[u8]) -> Vec<SseEvent> {
        let mut events = Vec::new();
        for part in chunk.split_inclusive(|b| *b == b'\n') {
            let Some(end) = part.strip_suffix(b"\n") else {
                self.buf.extend_from_slice(part);
                continue;
            };
            let line = if self.buf.is_empty() {
                end
            } else {
                self.buf.extend_from_slice(end);
                &self.buf[..]
            };
            let line = line.strip_suffix(b"\r").unwrap_or(line);
            self.pending
                .handle_line(&String::from_utf8_lossy(line), &mut events);
            self.buf.clear();
        }
        events
    }

    /// 流结束时调用：若还有没被空行收尾的数据，按规范不派发，直接丢弃。
    pub fn finish(&mut self) {
        self.buf.clear();
        self.pending.reset();
    }
}

impl Pending {
    fn handle_line(&mut self, line: &str, events: &mut Vec<SseEvent>) {
        if line.is_empty() {
            if !self.is_empty() {
                let event = self.take();
                self.reset();
                events.push(event);
            }
            return;
        }
        // 注释行 / 保活
        if line.starts_with(':') {
            return;
        }
        let (field, value) = match line.split_once(':') {
            Some((field, rest)) => (field, rest.strip_prefix(' ').unwrap_or(rest)),
            None => (line, ""),
        };
        match field {
            "data" => {
                if self.has_data {
                    self.data.push('\n');
                }
                self.data.push_str(value);
                self.has_data = true;
            }
            "event" => self.event = Some(value.to_owned()),
            "id" => self.id = Some(value.to_owned()),
            "retry" => {
                if let Ok(millis) = value.parse::<u64>() {
                    self.retry = Some(millis);
                }
            }
            // 未知字段按规范忽略
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn large_tool_arguments_survive_split_lines_and_following_events() {
        let mut parser = SseParser::new();
        let data = format!(r#"{{"arguments":"{}结尾"}}"#, "x".repeat(4 * 1024 * 1024));
        assert!(parser.push(b"data: ").is_empty());
        for chunk in data.as_bytes().chunks(65536) {
            assert!(parser.push(chunk).is_empty());
        }
        let events = parser.push(b"\r\n\r\ndata: ok\n\n");
        assert_eq!(events.len(), 2);
        assert_eq!(events[0].data, data);
        assert_eq!(events[1].data, "ok");
    }

    #[test]
    fn parses_single_event() {
        let mut parser = SseParser::new();
        let events = parser.push(b"event: delta\ndata: {\"a\":1}\n\n");
        assert_eq!(
            events,
            vec![SseEvent {
                event: Some("delta".into()),
                data: "{\"a\":1}".into(),
                id: None,
                retry: None,
            }]
        );
    }

    #[test]
    fn joins_multi_line_data_and_handles_comments() {
        let mut parser = SseParser::new();
        let events = parser.push(b": keep-alive\r\ndata: line1\r\ndata: line2\r\n\r\n");
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].data, "line1\nline2");
        assert_eq!(events[0].event, None);
        assert_eq!(events[0].name(), "message");
    }

    #[test]
    fn splits_across_chunks_including_utf8() {
        let mut parser = SseParser::new();
        let text = "data: 你好\n\n";
        let bytes = text.as_bytes();
        // 在 UTF-8 多字节字符中间切开
        let mut events = Vec::new();
        for chunk in [&bytes[..8], &bytes[8..11], &bytes[11..]] {
            events.extend(parser.push(chunk));
        }
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].data, "你好");
    }

    #[test]
    fn records_id_and_retry() {
        let mut parser = SseParser::new();
        let events = parser.push(b"id: 42\nretry: 1500\ndata: x\n\n");
        assert_eq!(events[0].id.as_deref(), Some("42"));
        assert_eq!(events[0].retry, Some(1500));
    }

    #[test]
    fn ignores_blank_dispatch_without_data() {
        let mut parser = SseParser::new();
        assert!(parser.push(b"\n\n").is_empty());
    }

    #[test]
    fn keeps_partial_line_until_newline() {
        let mut parser = SseParser::new();
        assert!(parser.push(b"data: par").is_empty());
        let events = parser.push(b"tial\n\n");
        assert_eq!(events[0].data, "partial");
    }
}
