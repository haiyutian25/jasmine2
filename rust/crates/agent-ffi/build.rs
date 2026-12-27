//! 构建脚本：扫描全部模块与默认 preset，调用纯函数装配器生成产物，
//! 写出内嵌产物字节、运行期注册表（含只读 UI 语法查询，按启用 features 过滤）与 Android 权限声明片段。

use agent_assembler::permission_map::{
    parse_permission_map, render_permission_manifest, resolve_android_permissions,
};
use agent_assembler::{AssemblyInput, ScannedModule, assemble};
use std::collections::BTreeSet;
use std::env;
use std::fs;
use std::path::{Path, PathBuf};

fn main() {
    println!("cargo:rerun-if-changed=build.rs");

    let manifest_dir = PathBuf::from(env::var("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR"));
    let rust_root = manifest_dir
        .parent()
        .and_then(Path::parent)
        .expect("agent-ffi 位于 rust/crates/agent-ffi")
        .to_path_buf();
    let out_dir = PathBuf::from(env::var("OUT_DIR").expect("OUT_DIR"));

    // 增量编译：修改 preset / 任意模块清单或 crate / 权限映射表均触发重跑。
    let preset_path = rust_root.join("default-preset.toml");
    let permission_map_path = rust_root.join("permission-map.toml");
    println!(
        "cargo:rerun-if-changed={}",
        manifest_dir.join("Cargo.toml").display()
    );
    println!("cargo:rerun-if-changed={}", preset_path.display());
    println!("cargo:rerun-if-changed={}", permission_map_path.display());
    for category in ["loops", "tools", "models", "uis"] {
        let category_dir = rust_root.join("crates").join(category);
        println!("cargo:rerun-if-changed={}", category_dir.display());
        if let Ok(entries) = fs::read_dir(&category_dir) {
            for entry in entries.flatten() {
                let module_dir = entry.path();
                if module_dir.is_dir() {
                    println!(
                        "cargo:rerun-if-changed={}",
                        module_dir.join("module.toml").display()
                    );
                    // 纯声明模块没有 Cargo.toml，监听不存在的文件会让每次构建失效。
                    // 上层目录监听已经覆盖后续新增文件。
                    let cargo = module_dir.join("Cargo.toml");
                    if cargo.is_file() {
                        println!("cargo:rerun-if-changed={}", cargo.display());
                    }
                }
            }
        }
    }

    let declared_features = read_declared_features(&manifest_dir.join("Cargo.toml"));
    let enabled_features = read_enabled_features();
    let modules = scan_modules(&rust_root);
    let preset_toml = fs::read_to_string(&preset_path).ok();

    let input = AssemblyInput {
        preset_toml,
        modules: modules.clone(),
        declared_features,
        enabled_features: enabled_features.clone(),
    };

    let artifact = match assemble(&input) {
        Ok(artifact) => artifact,
        Err(errors) => {
            for error in &errors {
                eprintln!("[agent-assembly] {error}");
            }
            panic!(
                "模块装配失败（preset: {}），共 {} 个错误，请修复后重新构建",
                preset_path.display(),
                errors.len()
            );
        }
    };

    // 内嵌产物：规范 JSON 字节，运行时直接消费同一份字节。
    let artifact_bytes = artifact.canonical_bytes();
    fs::write(out_dir.join("agent-artifact.json"), &artifact_bytes).expect("写出装配产物失败");

    // 运行期注册表：按启用 features 注册工具模块和 UI 语法查询。
    let mut tool_module_ids: Vec<String> = Vec::new();
    for module in &modules {
        if !enabled_features.contains(&module.dir_name) {
            continue;
        }
        let Ok(manifest) = agent_core::manifest::parse_manifest(&module.manifest_toml) else {
            continue;
        };
        if manifest.kind == agent_core::manifest::ModuleKind::Tool || manifest.id == "ui-openui" {
            tool_module_ids.push(manifest.id);
        }
    }
    tool_module_ids.sort();
    tool_module_ids.dedup();
    let registry_source = format!(
        "// 由 agent-ffi 构建脚本自动生成，请勿手工编辑。\npub const GENERATED_TOOL_MODULE_IDS: &[&str] = &[{}];\n",
        tool_module_ids
            .iter()
            .map(|id| format!("{id:?}"))
            .collect::<Vec<_>>()
            .join(", ")
    );
    fs::write(out_dir.join("registry.rs"), registry_source).expect("写出注册表失败");

    // Android 权限声明片段：依据权限映射表生成，缺失映射在构建期失败。
    let permission_map_text = fs::read_to_string(&permission_map_path).unwrap_or_else(|error| {
        panic!(
            "读取权限映射表 {} 失败：{error}",
            permission_map_path.display()
        );
    });
    let permission_map = parse_permission_map(&permission_map_text)
        .unwrap_or_else(|error| panic!("解析权限映射表失败：{error}"));
    let android_permissions =
        resolve_android_permissions(&artifact.runtime.permissions, &permission_map)
            .unwrap_or_else(|error| panic!("{error}"));
    let permission_manifest = render_permission_manifest(&android_permissions);
    fs::write(
        out_dir.join("android-permissions.xml"),
        &permission_manifest,
    )
    .expect("写出 Android 权限片段失败");

    // Gradle 构建时把权限声明片段输出到指定路径，由 AGP 作为 manifest 源纳入合并。
    println!("cargo:rerun-if-env-changed=AGENT_PERMISSION_MANIFEST_OUT");
    if let Ok(destination) = env::var("AGENT_PERMISSION_MANIFEST_OUT") {
        let destination_path = PathBuf::from(destination);
        if let Some(parent) = destination_path.parent() {
            fs::create_dir_all(parent).expect("创建权限清单输出目录失败");
        }
        fs::write(&destination_path, &permission_manifest).expect("写出 Android 权限声明片段失败");
    }

    println!(
        "cargo:warning=agent 装配完成：指纹 {}，模块 {}，工具 {}，权限 {}",
        artifact.fingerprint,
        artifact.modules.len(),
        artifact.runtime.tools.len(),
        artifact.runtime.permissions.len()
    );
}

fn read_declared_features(cargo_toml_path: &Path) -> BTreeSet<String> {
    let text = fs::read_to_string(cargo_toml_path).expect("读取 agent-ffi Cargo.toml 失败");
    let value: toml::Value = text.parse().expect("解析 agent-ffi Cargo.toml 失败");
    value
        .get("features")
        .and_then(toml::Value::as_table)
        .map(|table| table.keys().cloned().collect())
        .unwrap_or_default()
}

fn read_enabled_features() -> BTreeSet<String> {
    let mut enabled = BTreeSet::new();
    for (key, _) in env::vars() {
        if let Some(name) = key.strip_prefix("CARGO_FEATURE_") {
            let id = name.to_ascii_lowercase().replace('_', "-");
            enabled.insert(id);
        }
    }
    enabled
}

fn scan_modules(rust_root: &Path) -> Vec<ScannedModule> {
    let mut modules = Vec::new();
    for category in ["loops", "tools", "models", "uis"] {
        let category_dir = rust_root.join("crates").join(category);
        let Ok(entries) = fs::read_dir(&category_dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let module_dir = entry.path();
            if !module_dir.is_dir() {
                continue;
            }
            let manifest_path = module_dir.join("module.toml");
            let Ok(manifest_toml) = fs::read_to_string(&manifest_path) else {
                continue;
            };
            let dir_name = module_dir
                .file_name()
                .and_then(|name| name.to_str())
                .unwrap_or_default()
                .to_string();
            let relative_path = format!("crates/{category}/{dir_name}/module.toml");
            let cargo_toml = fs::read_to_string(module_dir.join("Cargo.toml")).ok();
            modules.push(ScannedModule {
                dir_name,
                dir_path: relative_path,
                category_dir: category.to_string(),
                manifest_toml,
                cargo_toml,
            });
        }
    }
    modules.sort_by(|left, right| left.dir_path.cmp(&right.dir_path));
    modules
}
