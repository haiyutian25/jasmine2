//! OpenAI 协议。
//!
//! 同一家的两种端点各自独立成模块：
//! - [`chat`]：`/chat/completions`，几乎所有「OpenAI 兼容」服务都支持；
//! - [`responses`]：`/responses`，OpenAI 新的 Responses API，事件更细。
//!
//! 用户在安卓端供应商页选择用哪一个，会话侧只把选择结果传进来。

pub mod chat;
pub mod responses;

/// 可选的 OpenAI 端点。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum OpenAiApi {
    /// `POST /chat/completions`
    #[default]
    ChatCompletions,
    /// `POST /responses`
    Responses,
}

impl OpenAiApi {
    /// 相对 baseUrl 的路径。
    pub fn path(self) -> &'static str {
        match self {
            Self::ChatCompletions => "chat/completions",
            Self::Responses => "responses",
        }
    }

    /// 稳定的字符串标识：落盘与跨 FFI 传递都用它。
    pub fn as_str(self) -> &'static str {
        match self {
            Self::ChatCompletions => "chat-completions",
            Self::Responses => "responses",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "chat-completions" | "chat" => Some(Self::ChatCompletions),
            "responses" => Some(Self::Responses),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn api_round_trips_through_string() {
        for api in [OpenAiApi::ChatCompletions, OpenAiApi::Responses] {
            assert_eq!(OpenAiApi::parse(api.as_str()), Some(api));
        }
        assert_eq!(
            OpenAiApi::parse("chat"),
            Some(OpenAiApi::ChatCompletions)
        );
        assert_eq!(OpenAiApi::parse("unknown"), None);
    }

    #[test]
    fn paths_match_the_documented_endpoints() {
        assert_eq!(OpenAiApi::ChatCompletions.path(), "chat/completions");
        assert_eq!(OpenAiApi::Responses.path(), "responses");
    }
}
