//! 运行期工具注册表：由组合根按启用的 features 显式注册各 Tool 模块处理器。

use agent_core::tool::ToolHandler;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

#[derive(Default, Clone)]
pub struct ToolRegistry {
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

    pub fn tool_names(&self) -> Vec<String> {
        self.handlers.keys().cloned().collect()
    }
}
