//! 运行期工具注册表：由组合根按启用的 features 显式注册各 Tool 模块处理器。

use agent_core::tool::ToolHandler;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

#[derive(Default, Clone)]
pub struct ToolRegistry {
    // 锁随阻塞任务持有到真正退出，避免超时后仍在执行的写操作与后续工具重叠。
    pub(crate) execution_gate: Arc<tokio::sync::RwLock<()>>,
    module_ids: BTreeSet<String>,
    handlers: BTreeMap<String, Arc<dyn ToolHandler>>,
}

impl ToolRegistry {
    pub fn new() -> Self {
        Self::default()
    }

    /// 注册一个 Tool 模块及其处理器集合。
    pub fn register_module(&mut self, module_id: &str, handlers: Vec<Arc<dyn ToolHandler>>) {
        self.module_ids.insert(module_id.to_string());
        for handler in handlers {
            self.handlers
                .entry(handler.spec().name.clone())
                .or_insert(handler);
        }
    }

    pub fn registered_module_ids(&self) -> Vec<String> {
        self.module_ids.iter().cloned().collect()
    }

    pub fn has_module(&self, module_id: &str) -> bool {
        self.module_ids.contains(module_id)
    }

    pub fn handler(&self, tool_name: &str) -> Option<&Arc<dyn ToolHandler>> {
        self.handlers.get(tool_name)
    }

    pub fn validate_tools(
        &self,
        tools: &[agent_core::ToolSpec],
    ) -> Result<(), crate::RuntimeError> {
        for spec in tools {
            let handler = self.handler(&spec.name).ok_or_else(|| {
                crate::RuntimeError::new(
                    "E_TOOL_NOT_FOUND",
                    format!("工具 {} 未注册处理器", spec.name),
                )
            })?;
            if handler.spec() != spec {
                return Err(crate::RuntimeError::new(
                    "E_TOOL_SPEC_MISMATCH",
                    format!("工具 {} 的处理器与装配规格不一致", spec.name),
                ));
            }
        }
        Ok(())
    }

    pub fn tool_names(&self) -> Vec<String> {
        self.handlers.keys().cloned().collect()
    }
}
