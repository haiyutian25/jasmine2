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
    NotFound,
    ConfirmationRequired,
    DuplicateCall,
    PermissionDenied(String),
    Cancelled,
    Timeout(u64),
    Other(String),
}

impl ToolError {
    pub fn code(&self) -> &'static str {
        match self {
            ToolError::NotFound => "E_TOOL_NOT_FOUND",
            ToolError::ConfirmationRequired => "E_TOOL_CONFIRMATION_REQUIRED",
            ToolError::DuplicateCall => "E_TOOL_DUPLICATE",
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
            ToolError::NotFound => f.write_str("工具未声明，请改用本次请求提供的工具"),
            ToolError::ConfirmationRequired => f.write_str("此操作需要用户确认，本次未执行"),
            ToolError::DuplicateCall => f.write_str("不自动重复执行非幂等操作，请先核实上次结果"),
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

/// UI 模块的只读语法查询。长文档来自已校验的产物，只在本轮 system 中提供，
/// 不经过不可信工具输出、不写入历史。协议结果只确认本次查询已完成。
pub const UI_REFERENCE: &str = "get_ui_reference";

pub struct UiReference;

impl UiReference {
    pub fn definition() -> ToolSpec {
        ToolSpec {
            name: UI_REFERENCE.into(),
            description: "当图表、卡片、表单、可操作清单或示意图比文字更有用，或需要更新已有组件时，先静默查询本轮可渲染组件的语法。普通问答、讨论代码或用户只要文字时直接回答。".into(),
            parameters: Json::obj([
                ("type", Json::str("object")),
                ("properties", Json::obj([])),
                ("additionalProperties", Json::Bool(false)),
            ]),
            execution: crate::ToolPolicy {
                parallel_safe: true,
                has_side_effects: false,
                idempotent: true,
                requires_confirmation: false,
            },
        }
    }
}

impl ToolHandler for UiReference {
    fn spec(&self) -> &ToolSpec {
        static SPEC: std::sync::LazyLock<ToolSpec> =
            std::sync::LazyLock::new(UiReference::definition);
        &SPEC
    }

    fn capabilities(&self, _: &Json) -> Result<Vec<String>, ToolError> {
        Ok(vec![])
    }

    fn execute(&self, _: &Json, _: &ToolContext<'_>) -> Result<ToolOutput, ToolError> {
        Ok(ToolOutput {
            content: r#"{"reference":"provided_for_this_turn"}"#.into(),
        })
    }
}
