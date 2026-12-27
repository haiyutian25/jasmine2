use agent_assembler::{AssemblyInput, ScannedModule, assemble};
use std::collections::BTreeSet;
use std::path::PathBuf;

fn features(items: &[&str]) -> BTreeSet<String> {
    items.iter().map(|item| item.to_string()).collect()
}

fn cargo(name: &str, version: &str) -> String {
    format!("[package]\nname = \"{name}\"\nversion = \"{version}\"\n")
}

fn loop_module(id: &str, version: &str) -> ScannedModule {
    ScannedModule {
        dir_name: id.to_string(),
        dir_path: format!("crates/loops/{id}/module.toml"),
        category_dir: "loops".to_string(),
        manifest_toml: format!(
            r###"
id = "{id}"
version = "{version}"
kind = "loop"
description = "测试循环"

[[prompts]]
section = "protocol"
text = "## 循环协议 按步骤执行。"

[loop]
max_model_calls = 4
max_tool_rounds = 3
require_final_answer = true
max_tool_output_tokens = 2000
tool_timeout_ms = 60000
max_parallel_tools = 4
"###
        ),
        cargo_toml: Some(cargo(id, version)),
    }
}

fn tool_module(
    id: &str,
    version: &str,
    tool_name: &str,
    permissions: &[&str],
    dependencies: &[(&str, &str)],
    conflicts: &[&str],
    policy: &str,
) -> ScannedModule {
    let mut manifest = format!(
        r#"
id = "{id}"
version = "{version}"
kind = "tool"
description = "测试工具"
permissions = [{permissions}]
conflicts = [{conflicts}]

[[prompts]]
section = "policy"
text = "{policy}"

[[tools]]
name = "{tool_name}"
description = "读取文件"
parameters = {{ type = "object", properties = {{ path = {{ type = "string" }} }}, required = ["path"], additionalProperties = false }}
"#,
        permissions = permissions
            .iter()
            .map(|value| format!("\"{value}\""))
            .collect::<Vec<_>>()
            .join(", "),
        conflicts = conflicts
            .iter()
            .map(|value| format!("\"{value}\""))
            .collect::<Vec<_>>()
            .join(", "),
    );
    if !dependencies.is_empty() {
        manifest.push_str("\n[dependencies]\n");
        for (dependency_id, requirement) in dependencies {
            manifest.push_str(&format!("{dependency_id} = \"{requirement}\"\n"));
        }
    }
    ScannedModule {
        dir_name: id.to_string(),
        dir_path: format!("crates/tools/{id}/module.toml"),
        category_dir: "tools".to_string(),
        manifest_toml: manifest,
        cargo_toml: Some(cargo(id, version)),
    }
}

fn model_module(id: &str) -> ScannedModule {
    ScannedModule {
        dir_name: id.to_string(),
        dir_path: format!("crates/models/{id}/module.toml"),
        category_dir: "models".to_string(),
        manifest_toml: format!(
            r#"
id = "{id}"
version = "0.1.0"
kind = "model"
description = "测试模型（纯清单）"

[model]
protocols = ["openai", "anthropic", "gemini"]
credential = "api_key"
supports_function_calling = true
supports_streaming = true
"#
        ),
        cargo_toml: None,
    }
}

fn default_modules() -> Vec<ScannedModule> {
    vec![
        loop_module("loop-react", "0.1.0"),
        tool_module(
            "tool-file",
            "0.1.0",
            "read_file",
            &["fs.sandbox.read"],
            &[],
            &[],
            "只读访问沙箱。",
        ),
        tool_module(
            "tool-http",
            "0.1.0",
            "http_get",
            &["net.domain:*"],
            &[],
            &[],
            "受控网络访问。",
        ),
        model_module("model-chat"),
    ]
}

fn default_input(modules: Vec<ScannedModule>, preset: &str) -> AssemblyInput {
    AssemblyInput {
        preset_toml: Some(preset.to_string()),
        modules,
        declared_features: features(&[
            "loop-react",
            "tool-file",
            "tool-http",
            "model-chat",
            "default",
        ]),
        enabled_features: features(&["loop-react", "tool-file", "model-chat", "default"]),
    }
}

fn default_preset() -> &'static str {
    "modules = [\"loop-react\", \"tool-file\"]\ndescription = \"默认组合\"\n"
}

fn codes(errors: &[agent_core::AssemblyError]) -> Vec<&'static str> {
    errors.iter().map(|error| error.code.as_str()).collect()
}

fn assemble_err(input: &AssemblyInput) -> Vec<agent_core::AssemblyError> {
    match assemble(input) {
        Ok(artifact) => panic!("期望装配失败，实际成功：{}", artifact.fingerprint),
        Err(errors) => errors,
    }
}

#[test]
fn default_combination_assembles_with_expected_sections_and_permissions() {
    let preset =
        "modules = [\"loop-react\", \"model-chat\", \"tool-file\"]\ndescription = \"默认组合\"\n";
    let artifact = assemble(&default_input(default_modules(), preset)).unwrap();
    assert_eq!(
        artifact
            .modules
            .iter()
            .map(|module| module.id.as_str())
            .collect::<Vec<_>>(),
        vec!["loop-react", "model-chat", "tool-file"]
    );
    assert_eq!(
        artifact.runtime.permissions,
        vec!["fs.sandbox.read".to_string()]
    );
    assert!(artifact.runtime.model_decl.is_some());
    assert_eq!(artifact.runtime.loop_decl.max_model_calls, 4);

    let pack = &artifact.prompt_pack;
    assert!(pack.instructions.contains("## 循环协议"));
    assert!(pack.instructions.contains("只读访问沙箱"));
    assert!(!pack.instructions.contains("受控网络访问"));
    assert!(!pack.instructions.contains("## 可用工具"));
    assert!(pack.open_ui.is_none());
    let tools = &artifact.runtime.tools;
    assert_eq!(tools.len(), 1);
    assert_eq!(tools[0].name, "read_file");
    assert!(
        !pack
            .instructions
            .contains(&tools[0].parameters.canonical_string())
    );
    assert!(!tools[0].execution.can_parallelize());

    // 规范化、指纹复算与回环稳定性。
    assert!(artifact.verify_fingerprint().is_ok());
    let bytes = artifact.canonical_bytes();
    let parsed = agent_core::Artifact::parse_bytes(&bytes).unwrap();
    assert_eq!(parsed, artifact);
    assert_eq!(parsed.canonical_bytes(), bytes);
    assert_eq!(parsed.compute_fingerprint(), artifact.fingerprint);
    assert_eq!(artifact.fingerprint.len(), 64);
}

#[test]
fn assembly_is_deterministic_and_ignores_non_preset_modules_even_when_enabled() {
    let first = assemble(&default_input(default_modules(), default_preset())).unwrap();
    let second = assemble(&default_input(default_modules(), default_preset())).unwrap();
    assert_eq!(first, second);
    assert_eq!(first.fingerprint, second.fingerprint);

    let mut all_enabled = default_input(default_modules(), default_preset());
    all_enabled.enabled_features.insert("tool-http".to_string());
    all_enabled
        .enabled_features
        .insert("model-chat".to_string());
    let artifact = assemble(&all_enabled).unwrap();
    assert_eq!(
        artifact, first,
        "开启全部 features 后产物仍只含 preset 模块"
    );
}

#[test]
fn tool_modules_can_be_selected_with_closure_and_model() {
    let mut input = default_input(
        default_modules(),
        "modules = [\"model-chat\", \"tool-http\", \"loop-react\"]\n",
    );
    input.enabled_features.insert("tool-http".to_string());
    input.enabled_features.insert("model-chat".to_string());
    let artifact = assemble(&input).unwrap();
    assert_eq!(
        artifact
            .modules
            .iter()
            .map(|module| module.id.as_str())
            .collect::<Vec<_>>(),
        vec!["loop-react", "model-chat", "tool-http"]
    );
    assert!(artifact.runtime.model_decl.is_some());
    assert_eq!(
        artifact.runtime.permissions,
        vec!["net.domain:*".to_string()]
    );
}

#[test]
fn manifest_errors_are_collected_and_reported() {
    let bad_tool = ScannedModule {
        dir_name: "tool-bad".to_string(),
        dir_path: "crates/tools/tool-bad/module.toml".to_string(),
        category_dir: "tools".to_string(),
        manifest_toml: r#"
id = "tool-bad"
version = "0.1.0"
kind = "tool"
description = "坏工具"
unknown_field = true

[[prompts]]
section = "protocol"
text = "非法段落"

[[tools]]
name = "x"
description = "x"
parameters = { type = "object", properties = { n = { type = "integer", minimum = 1.5 } } }
"#
        .to_string(),
        cargo_toml: Some(cargo("tool-bad", "0.1.0")),
    };
    let mut input = default_input(default_modules(), default_preset());
    input.modules.push(bad_tool);
    let errors = assemble_err(&input);
    assert!(
        codes(&errors)
            .iter()
            .all(|code| *code == "EMANIFESTINVALID")
    );
    assert!(
        errors
            .iter()
            .any(|error| error.module.as_deref() == Some("tool-bad")
                && error.reason.contains("Protocol"))
    );
    assert!(errors.iter().any(|error| error.reason.contains("浮点数")));
    assert!(errors.iter().any(|error| error.reason.contains("未知字段")));
}

#[test]
fn manifest_binding_and_feature_errors() {
    // 目录名与标识不一致 + 未声明 feature + 版本不一致。
    let mut mismatched = loop_module("loop-react", "0.1.0");
    mismatched.dir_name = "loop-other".to_string();
    let wrong_version = ScannedModule {
        dir_name: "tool-file".to_string(),
        dir_path: "crates/tools/tool-file/module.toml".to_string(),
        category_dir: "tools".to_string(),
        manifest_toml: tool_module(
            "tool-file",
            "0.2.0",
            "read_file",
            &["fs.sandbox.read"],
            &[],
            &[],
            "只读。",
        )
        .manifest_toml,
        // Cargo 版本保持 0.1.0，与清单 0.2.0 不一致。
        cargo_toml: Some(cargo("tool-file", "0.1.0")),
    };
    let mut input = default_input(vec![mismatched, wrong_version], default_preset());
    input.declared_features = features(&["loop-react"]);
    let errors = assemble_err(&input);
    assert!(
        errors
            .iter()
            .all(|error| error.code.as_str() == "EMANIFESTINVALID")
    );
    assert!(errors.iter().any(|error| error.reason.contains("目录名")));
    assert!(
        errors
            .iter()
            .any(|error| error.reason.contains("未声明对应 feature"))
    );
    assert!(
        errors
            .iter()
            .any(|error| error.reason.contains("Cargo.toml 版本"))
    );

    // Model 类必须为纯清单。
    let mut model_with_crate = model_module("model-chat");
    model_with_crate.cargo_toml = Some(cargo("model-chat", "0.1.0"));
    let errors = assemble_err(&default_input(
        vec![loop_module("loop-react", "0.1.0"), model_with_crate],
        default_preset(),
    ));
    assert!(errors.iter().any(|error| error.reason.contains("纯清单")));
}

#[test]
fn memory_kind_is_rejected() {
    let memory = ScannedModule {
        dir_name: "memory-demo".to_string(),
        dir_path: "crates/loops/memory-demo/module.toml".to_string(),
        category_dir: "loops".to_string(),
        manifest_toml: r#"
id = "memory-demo"
version = "0.1.0"
kind = "memory"
description = "预留"
"#
        .to_string(),
        cargo_toml: None,
    };
    let errors = assemble_err(&default_input(
        vec![loop_module("loop-react", "0.1.0"), memory],
        default_preset(),
    ));
    assert!(
        errors
            .iter()
            .any(|error| error.code.as_str() == "EMANIFESTINVALID"
                && error.reason.contains("Memory"))
    );
}

#[test]
fn preset_invalid_cases() {
    // 缺少 preset 文件。
    let mut input = default_input(default_modules(), default_preset());
    input.preset_toml = None;
    let errors = assemble_err(&input);
    assert_eq!(codes(&errors), vec!["EPRESETINVALID"]);

    // 语法错误。
    let errors = assemble_err(&default_input(default_modules(), "modules = ["));
    assert!(codes(&errors).contains(&"EPRESETINVALID"));

    // 未知字段、重复模块、类型错误全部一次收集。
    let errors = assemble_err(&default_input(
        default_modules(),
        "modules = [\"loop-react\", \"loop-react\", 3]\nunknown = 1\ndescription = 42\n",
    ));
    let error_codes = codes(&errors);
    assert!(error_codes.iter().all(|code| *code == "EPRESETINVALID"));
    assert!(errors.iter().any(|error| error.reason.contains("未知字段")));
    assert!(errors.iter().any(|error| error.reason.contains("重复项")));
    assert!(
        errors
            .iter()
            .any(|error| error.reason.contains("必须是字符串"))
    );
}

#[test]
fn unknown_module_and_missing_dependency_are_distinguished() {
    // preset 引用不存在的模块。
    let errors = assemble_err(&default_input(
        default_modules(),
        "modules = [\"loop-react\", \"tool-file\", \"tool-missing\"]\n",
    ));
    assert!(
        errors
            .iter()
            .any(|error| error.code.as_str() == "EUNKNOWNMODULE"
                && error.reason.contains("tool-missing"))
    );

    // 依赖目标存在于扫描集合但未入选 preset → EMISSINGDEP。
    let mut modules = default_modules();
    modules[1] = tool_module(
        "tool-file",
        "0.1.0",
        "read_file",
        &["fs.sandbox.read"],
        &[("tool-http", "^0.1.0")],
        &[],
        "只读。",
    );
    let errors = assemble_err(&default_input(modules, default_preset()));
    assert!(codes(&errors).contains(&"EMISSINGDEP"));
    assert!(!codes(&errors).contains(&"EUNKNOWNMODULE"));

    // 依赖目标根本不存在 → EUNKNOWNMODULE。
    let mut new_modules = default_modules();
    new_modules[1] = tool_module(
        "tool-file",
        "0.1.0",
        "read_file",
        &["fs.sandbox.read"],
        &[("tool-ghost", "^0.1.0")],
        &[],
        "只读。",
    );
    let errors = assemble_err(&default_input(new_modules, default_preset()));
    assert!(codes(&errors).contains(&"EUNKNOWNMODULE"));
}

#[test]
fn duplicate_module_even_outside_preset() {
    let mut modules = default_modules();
    let duplicate = ScannedModule {
        dir_name: "tool-file".to_string(),
        dir_path: "crates/tools-copy/tool-file/module.toml".to_string(),
        category_dir: "tools".to_string(),
        manifest_toml: modules[1].manifest_toml.clone(),
        cargo_toml: modules[1].cargo_toml.clone(),
    };
    modules.push(duplicate);
    let errors = assemble_err(&default_input(modules, default_preset()));
    assert!(codes(&errors).contains(&"EDUPLICATEMODULE"));
    assert!(
        errors
            .iter()
            .any(|error| error.code.as_str() == "EDUPLICATEMODULE"
                && error.module.as_deref() == Some("tool-file"))
    );
}

#[test]
fn feature_not_enabled_version_mismatch_conflict_and_tool_name_conflict() {
    // EFEATURENOT_ENABLED：preset 选了未启用 feature 的 tool-http。
    let errors = assemble_err(&default_input(
        default_modules(),
        "modules = [\"loop-react\", \"tool-http\"]\n",
    ));
    assert!(codes(&errors).contains(&"EFEATURENOT_ENABLED"));

    // EVERSIONMISMATCH。
    let mut modules = default_modules();
    modules[1] = tool_module(
        "tool-file",
        "0.1.0",
        "read_file",
        &["fs.sandbox.read"],
        &[("tool-http", "^2.0.0")],
        &[],
        "只读。",
    );
    modules[2] = tool_module(
        "tool-http",
        "0.1.0",
        "http_get",
        &["net.domain:*"],
        &[],
        &[],
        "网络。",
    );
    let mut input = default_input(
        modules,
        "modules = [\"loop-react\", \"tool-file\", \"tool-http\"]\n",
    );
    input.enabled_features.insert("tool-http".to_string());
    let errors = assemble_err(&input);
    assert!(codes(&errors).contains(&"EVERSIONMISMATCH"));

    // E_CONFLICT（对称闭包：仅一方声明即可）。
    let mut modules = default_modules();
    modules[1] = tool_module(
        "tool-file",
        "0.1.0",
        "read_file",
        &["fs.sandbox.read"],
        &[],
        &["tool-http"],
        "只读。",
    );
    let mut input = default_input(
        modules,
        "modules = [\"loop-react\", \"tool-file\", \"tool-http\"]\n",
    );
    input.enabled_features.insert("tool-http".to_string());
    let errors = assemble_err(&input);
    assert!(codes(&errors).contains(&"E_CONFLICT"));

    // ETOOLNAME_CONFLICT：两个入选模块声明同名工具。
    let mut modules = default_modules();
    modules[2] = tool_module(
        "tool-http",
        "0.1.0",
        "read_file",
        &["net.domain:*"],
        &[],
        &[],
        "网络。",
    );
    let mut input = default_input(
        modules,
        "modules = [\"loop-react\", \"tool-file\", \"tool-http\"]\n",
    );
    input.enabled_features.insert("tool-http".to_string());
    let errors = assemble_err(&input);
    assert!(codes(&errors).contains(&"ETOOLNAME_CONFLICT"));
}

#[test]
fn tools_cannot_impersonate_the_internal_ui_reference() {
    let mut modules = default_modules();
    modules[1] = tool_module(
        "tool-file",
        "0.1.0",
        agent_core::tool::UI_REFERENCE,
        &[],
        &[],
        &[],
        "普通工具",
    );
    let errors = assemble_err(&default_input(modules, default_preset()));
    assert!(codes(&errors).contains(&"ETOOLNAME_CONFLICT"));
}

#[test]
fn dependency_cycle_reports_path() {
    let modules = vec![
        loop_module("loop-react", "0.1.0"),
        tool_module(
            "tool-a",
            "0.1.0",
            "tool_a",
            &[],
            &[("tool-b", "^0.1.0")],
            &[],
            "A。",
        ),
        tool_module(
            "tool-b",
            "0.1.0",
            "tool_b",
            &[],
            &[("tool-a", "^0.1.0")],
            &[],
            "B。",
        ),
    ];
    let mut input = default_input(
        modules,
        "modules = [\"loop-react\", \"tool-a\", \"tool-b\"]\n",
    );
    input.enabled_features.insert("tool-a".to_string());
    input.enabled_features.insert("tool-b".to_string());
    let errors = assemble_err(&input);
    let cycle = errors
        .iter()
        .find(|error| error.code.as_str() == "E_CYCLE")
        .expect("必须报告 E_CYCLE");
    assert!(cycle.reason.contains("tool-a"));
    assert!(cycle.reason.contains("tool-b"));
    assert!(cycle.reason.contains("->"));
}

#[test]
fn kind_cardinality_requires_exactly_one_loop_and_at_most_one_model() {
    // 没有 Loop。
    let errors = assemble_err(&default_input(
        default_modules(),
        "modules = [\"tool-file\"]\n",
    ));
    assert!(codes(&errors).contains(&"EKINDCARDINALITY"));

    // 两个 Model。
    let modules = vec![
        loop_module("loop-react", "0.1.0"),
        model_module("model-a"),
        model_module("model-b"),
    ];
    let mut input = default_input(
        modules,
        "modules = [\"loop-react\", \"model-a\", \"model-b\"]\n",
    );
    input.enabled_features.insert("model-a".to_string());
    input.enabled_features.insert("model-b".to_string());
    let errors = assemble_err(&input);
    assert!(codes(&errors).contains(&"EKINDCARDINALITY"));

    // 两个 Loop。
    let modules = vec![
        loop_module("loop-react", "0.1.0"),
        loop_module("loop-other", "0.1.0"),
    ];
    let mut input = default_input(modules, "modules = [\"loop-react\", \"loop-other\"]\n");
    input.enabled_features.insert("loop-other".to_string());
    let errors = assemble_err(&input);
    assert!(codes(&errors).contains(&"EKINDCARDINALITY"));
}

#[test]
fn topological_order_is_kahn_lexicographic() {
    let mut modules = vec![loop_module("loop-react", "0.1.0")];
    modules.push(tool_module(
        "tool-a",
        "0.1.0",
        "tool_a",
        &[],
        &[("tool-b", "^0.1.0")],
        &[],
        "A。",
    ));
    modules.push(tool_module(
        "tool-b",
        "0.1.0",
        "tool_b",
        &[],
        &[("tool-c", "^0.1.0")],
        &[],
        "B。",
    ));
    modules.push(tool_module(
        "tool-c",
        "0.1.0",
        "tool_c",
        &[],
        &[],
        &[],
        "C。",
    ));
    modules.push(tool_module(
        "tool-d",
        "0.1.0",
        "tool_d",
        &[],
        &[],
        &[],
        "D。",
    ));
    let mut input = default_input(
        modules,
        "modules = [\"loop-react\", \"tool-a\", \"tool-b\", \"tool-c\", \"tool-d\"]\n",
    );
    for id in ["tool-a", "tool-b", "tool-c", "tool-d"] {
        input.declared_features.insert(id.to_string());
        input.enabled_features.insert(id.to_string());
    }
    let artifact = assemble(&input).unwrap();
    assert_eq!(
        artifact
            .modules
            .iter()
            .map(|module| module.id.as_str())
            .collect::<Vec<_>>(),
        vec!["loop-react", "tool-c", "tool-b", "tool-a", "tool-d"]
    );
    // 工具列表按模块拓扑序排列。
    assert_eq!(
        artifact
            .runtime
            .tools
            .iter()
            .map(|tool| tool.name.as_str())
            .collect::<Vec<_>>(),
        vec!["tool_c", "tool_b", "tool_a", "tool_d"]
    );
}

#[test]
fn collects_all_errors_in_one_pass() {
    // 同时触发：preset 未知模块、缺失依赖、互斥、工具重名、基数。
    let mut modules = default_modules();
    modules[1] = tool_module(
        "tool-file",
        "0.1.0",
        "read_file",
        &["fs.sandbox.read"],
        &[("model-chat", "^0.1.0")],
        &["tool-http"],
        "只读。",
    );
    modules[2] = tool_module(
        "tool-http",
        "0.1.0",
        "read_file",
        &["net.domain:*"],
        &[],
        &[],
        "网络。",
    );
    let mut input = default_input(
        modules,
        "modules = [\"tool-file\", \"tool-http\", \"tool-ghost\"]\n",
    );
    input.enabled_features.insert("tool-http".to_string());
    let errors = assemble_err(&input);
    let error_codes = codes(&errors);
    for expected in [
        "EUNKNOWNMODULE",
        "EMISSINGDEP",
        "E_CONFLICT",
        "ETOOLNAME_CONFLICT",
        "EKINDCARDINALITY",
    ] {
        assert!(
            error_codes.contains(&expected),
            "缺少预期错误码 {expected}，实际 {error_codes:?}"
        );
    }
}

/// 黄金快照：读取真实 workspace 的模块清单与默认 preset 装配，与快照全文与指纹比对。
#[test]
fn golden_snapshot_default_combination() {
    let rust_root = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .parent()
        .unwrap()
        .to_path_buf();
    let mut modules = Vec::new();
    for category in ["loops", "tools", "models", "uis"] {
        let category_dir = rust_root.join("crates").join(category);
        let Ok(entries) = std::fs::read_dir(&category_dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let module_dir = entry.path();
            if !module_dir.is_dir() {
                continue;
            }
            let Ok(manifest_toml) = std::fs::read_to_string(module_dir.join("module.toml")) else {
                continue;
            };
            let dir_name = module_dir
                .file_name()
                .unwrap()
                .to_string_lossy()
                .to_string();
            modules.push(ScannedModule {
                dir_path: format!("crates/{category}/{dir_name}/module.toml"),
                dir_name,
                category_dir: category.to_string(),
                manifest_toml,
                cargo_toml: std::fs::read_to_string(module_dir.join("Cargo.toml")).ok(),
            });
        }
    }
    modules.sort_by(|left, right| left.dir_path.cmp(&right.dir_path));
    let preset_path = rust_root.join("default-preset.toml");
    let input = AssemblyInput {
        preset_toml: std::fs::read_to_string(&preset_path).ok(),
        modules,
        declared_features: features(&[
            "loop-react",
            "tool-echo",
            "model-chat",
            "ui-openui",
            "default",
        ]),
        enabled_features: features(&[
            "loop-react",
            "tool-echo",
            "model-chat",
            "ui-openui",
            "default",
        ]),
    };
    let artifact = assemble(&input).expect("默认组合必须装配成功");
    let golden_path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("golden")
        .join("default-artifact.json");
    if std::env::var("UPDATE_GOLDEN").as_deref() == Ok("1") {
        std::fs::create_dir_all(golden_path.parent().unwrap()).unwrap();
        std::fs::write(&golden_path, artifact.canonical_bytes()).unwrap();
        eprintln!("golden updated, fingerprint = {}", artifact.fingerprint);
        return;
    }
    let golden = std::fs::read_to_string(&golden_path)
        .unwrap_or_else(|error| panic!("读取黄金快照 {} 失败：{error}", golden_path.display()));
    assert_eq!(
        artifact.canonical_bytes(),
        golden.as_bytes(),
        "规范化产物全文必须与黄金快照逐字节一致"
    );
    let golden_artifact = agent_core::Artifact::parse_str(&golden).unwrap();
    assert_eq!(artifact.fingerprint, golden_artifact.fingerprint);
}
