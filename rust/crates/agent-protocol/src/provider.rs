//! 供应商协议标识。
//!
//! 跨层与跨 FFI 都传这个枚举：安卓端按用户在供应商页的选择填，Rust 侧据此决定
//! 用哪套请求/响应格式，以及鉴权头怎么拼。

/// 供应商使用的接口协议。
///
/// 与安卓端 `ProviderProtocol` 的落盘字符串保持一致（`openai` / `anthropic` / `gemini`）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ProviderProtocol {
    /// OpenAI 兼容的 `/chat/completions`，绝大多数网关也走这套。
    #[default]
    OpenAi,
    /// Anthropic Messages API：`/v1/messages`。
    Anthropic,
    /// Google Gemini：`models/{model}:generateContent`。
    Gemini,
}

impl ProviderProtocol {
    /// 稳定的字符串标识，落盘与跨 FFI 都用它。
    pub fn as_str(self) -> &'static str {
        match self {
            Self::OpenAi => "openai",
            Self::Anthropic => "anthropic",
            Self::Gemini => "gemini",
        }
    }

    /// 从字符串还原；未知值返回 `None`，由调用方决定是报配置错误还是降级。
    pub fn parse(value: &str) -> Option<Self> {
        match value.trim().to_ascii_lowercase().as_str() {
            "openai" => Some(Self::OpenAi),
            "anthropic" => Some(Self::Anthropic),
            "gemini" => Some(Self::Gemini),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wire_names_round_trip() {
        for protocol in [
            ProviderProtocol::OpenAi,
            ProviderProtocol::Anthropic,
            ProviderProtocol::Gemini,
        ] {
            assert_eq!(ProviderProtocol::parse(protocol.as_str()), Some(protocol));
        }
    }

    #[test]
    fn parse_tolerates_case_and_padding() {
        assert_eq!(
            ProviderProtocol::parse(" Gemini "),
            Some(ProviderProtocol::Gemini)
        );
        assert_eq!(
            ProviderProtocol::parse("OPENAI"),
            Some(ProviderProtocol::OpenAi)
        );
        assert_eq!(ProviderProtocol::parse("azure"), None);
    }
}
