//! Responses 流式事件的对外类型。
//!
//! 原生事件很多（生命周期、内容块、工具调用……），这里只暴露上层真正需要的三件事：
//! 有没有新文本、是否结束、是否失败。

use super::types::StreamEvent;

#[derive(Debug, Clone)]
pub struct ResponseStreamEvent {
    inner: StreamEvent,
}

impl ResponseStreamEvent {
    pub(crate) fn new(inner: StreamEvent) -> Self {
        Self { inner }
    }

    /// 增量文本；只有 `response.output_text.delta` 会带。
    pub fn text(&self) -> Option<&str> {
        match &self.inner {
            StreamEvent::OutputTextDelta { delta } if !delta.is_empty() => Some(delta),
            _ => None,
        }
    }

    /// 增量思考内容；只有 `response.reasoning_text.delta` 会带。
    ///
    /// 推理模型会先流一段 `reasoning()`（这段时间 `text()` 一直是 `None`），
    /// 再流正文，上层可据此显示「思考中」。
    pub fn reasoning(&self) -> Option<&str> {
        match &self.inner {
            StreamEvent::ReasoningTextDelta { delta } if !delta.is_empty() => Some(delta),
            _ => None,
        }
    }

    /// 整条回复是否已完成。
    pub fn is_completed(&self) -> bool {
        matches!(self.inner, StreamEvent::Completed)
    }

    /// 整条回复是否被服务端截断。
    ///
    /// 截断的流不会发 `response.completed`，也不带失败原因，
    /// 只靠 `is_completed()` 判断会把这种情况当成异常中断。
    pub fn is_incomplete(&self) -> bool {
        matches!(self.inner, StreamEvent::Incomplete)
    }

    /// 失败原因；没有失败就是 `None`。
    pub fn failure(&self) -> Option<String> {
        match &self.inner {
            StreamEvent::Failed { message } => Some(
                message
                    .clone()
                    .unwrap_or_else(|| "response.failed".to_owned()),
            ),
            StreamEvent::Error { message } => Some(
                message
                    .clone()
                    .unwrap_or_else(|| "error".to_owned()),
            ),
            _ => None,
        }
    }
}
