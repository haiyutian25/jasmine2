use crate::cancel::CancelToken;
use crate::json::Json;
use crate::manifest::ToolSpec;
use std::fmt;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ToolCall {
    pub id: String,
    pub name: String,
    pub arguments: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ToolOutput {
    pub content: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ToolError {
    InvalidArguments(String),
    PermissionDenied(String),
    Cancelled,
    Timeout(u64),
    Other(String),
}

impl ToolError {
    pub fn code(&self) -> &'static str {
        match self {
            ToolError::InvalidArguments(_) => "E_TOOL_ARGS",
            ToolError::PermissionDenied(_) => "E_PERMISSION_DENIED",
            ToolError::Cancelled => "E_CANCELLED",
            ToolError::Timeout(_) => "E_TOOL_TIMEOUT",
            ToolError::Other(_) => "E_TOOL_ERROR",
        }
    }
}

impl fmt::Display for ToolError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ToolError::InvalidArguments(message) => write!(f, "参数非法：{message}"),
            ToolError::PermissionDenied(message) => write!(f, "权限不足：{message}"),
            ToolError::Cancelled => f.write_str("操作已取消"),
            ToolError::Timeout(ms) => write!(f, "工具执行超过 {ms}ms 超时"),
            ToolError::Other(message) => f.write_str(message),
        }
    }
}

impl std::error::Error for ToolError {}

/// 工具执行上下文：由 runtime 注入取消令牌。
pub struct ToolContext<'a> {
    pub cancel: &'a CancelToken,
}

/// 工具处理器接口：规格、能力推导与执行。
pub trait ToolHandler: Send + Sync {
    fn spec(&self) -> &ToolSpec;

    /// 由调用参数推导本次调用所需声明式能力。
    fn capabilities(&self, args: &Json) -> Result<Vec<String>, ToolError>;

    fn execute(&self, args: &Json, ctx: &ToolContext<'_>) -> Result<ToolOutput, ToolError>;
}
