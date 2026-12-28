//! Loop 模块：仅提供清单声明与一致性测试；运行时一律消费装配产物，不调用模块代码。

/// 编译期内嵌清单：与构建脚本扫描的磁盘文件同源。
pub const MANIFEST_TOML: &str = include_str!("../module.toml");

#[cfg(test)]
mod tests {
    use agent_core::manifest::{ModuleKind, PromptSection, parse_manifest};

    #[test]
    fn manifest_matches_contract() {
        let manifest = parse_manifest(super::MANIFEST_TOML).expect("模块清单必须合法");
        assert_eq!(manifest.id, env!("CARGO_PKG_NAME"));
        assert_eq!(manifest.version, env!("CARGO_PKG_VERSION"));
        assert_eq!(manifest.kind, ModuleKind::Loop);
        assert!(manifest.tools.is_empty());
        let config = manifest.loop_config.expect("Loop 模块必须声明 [loop]");
        config.validate().unwrap();
        assert!(config.require_final_answer);
        assert_eq!(config.max_parallel_tools, 4);
        assert_eq!(config.tool_timeout_ms, 60_000);
        assert!(
            manifest
                .prompts
                .iter()
                .any(|fragment| fragment.section == PromptSection::Protocol)
        );
        assert!(manifest.prompts.iter().all(|fragment| {
            fragment.section != PromptSection::Identity && fragment.section != PromptSection::Tools
        }));
    }
}
