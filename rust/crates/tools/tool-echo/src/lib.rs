//! 简单回显工具模块：清单声明 + 工具处理器 + 能力推导函数。

use agent_core::Json;
use agent_core::manifest::ToolSpec;
use agent_core::tool::{ToolContext, ToolError, ToolHandler, ToolOutput};
use std::sync::Arc;

/// 编译期内嵌清单：与构建脚本扫描的磁盘文件同源。
pub const MANIFEST_TOML: &str = include_str!("../module.toml");

pub const ECHO_TOOL_NAME: &str = "echo";

fn echo_spec() -> ToolSpec {
    ToolSpec {
        execution: agent_core::ToolPolicy {
            parallel_safe: true,
            has_side_effects: false,
            idempotent: true,
            requires_confirmation: false,
        },
        name: ECHO_TOOL_NAME.to_string(),
        description: "返回给定文本的原文内容。".to_string(),
        parameters: Json::obj([
            ("type", Json::str("object")),
            (
                "properties",
                Json::obj([(
                    "text",
                    Json::obj([
                        ("type", Json::str("string")),
                        ("description", Json::str("要回显的文本内容")),
                    ]),
                )]),
            ),
            ("required", Json::Array(vec![Json::str("text")])),
            ("additionalProperties", Json::Bool(false)),
        ]),
    }
}

pub struct EchoTool {
    spec: ToolSpec,
}

impl Default for EchoTool {
    fn default() -> Self {
        Self::new()
    }
}

impl EchoTool {
    pub fn new() -> Self {
        Self { spec: echo_spec() }
    }
}

impl ToolHandler for EchoTool {
    fn spec(&self) -> &ToolSpec {
        &self.spec
    }

    /// 回显不需要任何声明式能力（不访问文件、网络或其它受控资源）。
    fn capabilities(&self, args: &Json) -> Result<Vec<String>, ToolError> {
        read_text(args)?;
        Ok(Vec::new())
    }

    fn execute(&self, args: &Json, ctx: &ToolContext<'_>) -> Result<ToolOutput, ToolError> {
        if ctx.cancel.is_cancelled() {
            return Err(ToolError::Cancelled);
        }
        let text = read_text(args)?;
        Ok(ToolOutput {
            content: text.to_string(),
        })
    }
}

fn read_text(args: &Json) -> Result<&str, ToolError> {
    args.get("text")
        .and_then(Json::as_str)
        .ok_or_else(|| ToolError::InvalidArguments("缺少字符串参数 text".to_string()))
}

/// 模块对外提供的工具处理器集合。
pub fn tool_handlers() -> Vec<Arc<dyn ToolHandler>> {
    vec![Arc::new(EchoTool::new())]
}

/// 一致性校验辅助：回显工具不声明任何权限。
pub fn manifest_permissions() -> Vec<String> {
    Vec::new()
}

#[cfg(test)]
mod tests {
    use super::*;
    use agent_core::CancelToken;
    use agent_core::manifest::parse_manifest;

    #[test]
    fn handler_matches_manifest() {
        let manifest = parse_manifest(super::MANIFEST_TOML).expect("模块清单必须合法");
        assert_eq!(manifest.id, env!("CARGO_PKG_NAME"));
        assert_eq!(manifest.version, env!("CARGO_PKG_VERSION"));
        let handlers = tool_handlers();
        assert_eq!(manifest.tools.len(), handlers.len());
        for declared in &manifest.tools {
            let handler = handlers
                .iter()
                .find(|handler| handler.spec().name == declared.name)
                .expect("清单声明的工具必须有对应处理器");
            assert_eq!(handler.spec(), declared);
        }
        assert_eq!(manifest.permissions, super::manifest_permissions());
        assert!(manifest.permissions.is_empty());
    }

    #[test]
    fn derives_no_capabilities_and_echoes_text() {
        let handler = EchoTool::new();
        let cancel = CancelToken::new();
        let ctx = ToolContext { cancel: &cancel };
        let args = Json::obj([("text", Json::str("hello tool"))]);
        assert!(handler.capabilities(&args).unwrap().is_empty());
        let output = handler.execute(&args, &ctx).unwrap();
        assert_eq!(output.content, "hello tool");

        let error = handler
            .execute(&Json::obj([("text", Json::int(1))]), &ctx)
            .unwrap_err();
        assert!(matches!(error, ToolError::InvalidArguments(_)));

        let error = handler.execute(&Json::obj([]), &ctx).unwrap_err();
        assert!(matches!(error, ToolError::InvalidArguments(_)));

        cancel.cancel();
        let error = handler.execute(&args, &ctx).unwrap_err();
        assert!(matches!(error, ToolError::Cancelled));
    }
}
