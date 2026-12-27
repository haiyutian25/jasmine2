use crate::json::Json;
use crate::schema::validate_schema;

const TOP_LEVEL_KEYS: &[&str] = &[
    "id",
    "version",
    "kind",
    "description",
    "prompts",
    "tools",
    "dependencies",
    "conflicts",
    "permissions",
    "loop",
    "model",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ModuleKind {
    Loop,
    Tool,
    Model,
    Ui,
}

impl ModuleKind {
    pub fn as_str(self) -> &'static str {
        match self {
            ModuleKind::Loop => "loop",
            ModuleKind::Tool => "tool",
            ModuleKind::Model => "model",
            ModuleKind::Ui => "ui",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PromptSection {
    Identity,
    Protocol,
    Tools,
    Policy,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PromptFragment {
    pub section: PromptSection,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ToolSpec {
    pub name: String,
    pub description: String,
    pub parameters: Json,
    pub execution: ToolPolicy,
}

/// 省略调度字段的工具按有副作用、不可重试、串行处理。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ToolPolicy {
    pub parallel_safe: bool,
    pub has_side_effects: bool,
    pub idempotent: bool,
    pub requires_confirmation: bool,
}

impl Default for ToolPolicy {
    fn default() -> Self {
        Self {
            parallel_safe: false,
            has_side_effects: true,
            idempotent: false,
            requires_confirmation: false,
        }
    }
}

impl ToolPolicy {
    pub fn can_parallelize(self) -> bool {
        self.parallel_safe && !self.has_side_effects && self.idempotent
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Dependency {
    pub id: String,
    pub version_req: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LoopConfig {
    pub max_model_calls: u32,
    pub max_tool_rounds: u32,
    pub require_final_answer: bool,
    pub max_tool_output_tokens: u32,
    pub tool_timeout_ms: u32,
    pub max_parallel_tools: u32,
}

impl LoopConfig {
    pub fn validate(&self) -> Result<(), String> {
        if self.max_model_calls == 0
            || self.max_tool_output_tokens == 0
            || self.tool_timeout_ms == 0
            || self.max_parallel_tools == 0
        {
            return Err("模型调用次数、工具输出上限、超时和并行度必须大于零".into());
        }
        if self.max_tool_rounds > self.max_model_calls - u32::from(self.require_final_answer) {
            return Err("工具轮次超过可用模型调用次数，要求最终回答时须预留一次调用".into());
        }
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModelConfig {
    pub protocols: Vec<String>,
    pub credential: String,
    pub supports_function_calling: bool,
    pub supports_streaming: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Manifest {
    pub id: String,
    pub version: String,
    pub kind: ModuleKind,
    pub description: String,
    pub prompts: Vec<PromptFragment>,
    pub tools: Vec<ToolSpec>,
    pub dependencies: Vec<Dependency>,
    pub conflicts: Vec<String>,
    pub permissions: Vec<String>,
    pub loop_config: Option<LoopConfig>,
    pub model_config: Option<ModelConfig>,
}

type Table = toml::map::Map<String, toml::Value>;

/// 解析并校验单个模块清单（字段级校验，不做跨模块校验）。
/// 返回全部问题，不因首个错误中断。
pub fn parse_manifest(text: &str) -> Result<Manifest, Vec<String>> {
    let root: toml::Value = match text.parse() {
        Ok(value) => value,
        Err(error) => return Err(vec![format!("TOML 语法错误：{error}")]),
    };
    let Some(table) = root.as_table() else {
        return Err(vec!["清单根节点必须是 TOML 表".to_string()]);
    };
    let mut errors = Vec::new();
    for key in table.keys() {
        if !TOP_LEVEL_KEYS.contains(&key.as_str()) {
            errors.push(format!("未知字段：{key}"));
        }
    }

    let id = read_string(table, "id", &mut errors);
    let version = read_string(table, "version", &mut errors);
    if let Some(version_text) = &version {
        if semver::Version::parse(version_text).is_err() {
            errors.push(format!("version 不是合法 semver：{version_text}"));
        }
    }
    let kind = read_kind(table, &mut errors);
    let description = read_string(table, "description", &mut errors);

    let prompts = read_prompts(table, kind, &mut errors);
    if kind == Some(ModuleKind::Ui)
        && !prompts
            .iter()
            .any(|fragment| fragment.section == PromptSection::Policy)
    {
        errors.push("Ui 类模块必须声明至少一个 policy 提示词片段".to_string());
    }
    let tools = read_tools(table, kind, &mut errors);
    let dependencies = read_dependencies(table, &mut errors);
    let conflicts = read_string_array(table, "conflicts", &mut errors);
    let permissions = read_string_array(table, "permissions", &mut errors);
    let loop_config = read_loop_config(table, kind, &mut errors);
    let model_config = read_model_config(table, kind, &mut errors);

    if !errors.is_empty() {
        return Err(errors);
    }

    Ok(Manifest {
        id: id.unwrap_or_default(),
        version: version.unwrap_or_default(),
        kind: kind.unwrap_or(ModuleKind::Tool),
        description: description.unwrap_or_default(),
        prompts,
        tools,
        dependencies,
        conflicts,
        permissions,
        loop_config,
        model_config,
    })
}

fn read_string(table: &Table, key: &str, errors: &mut Vec<String>) -> Option<String> {
    match table.get(key) {
        None => {
            errors.push(format!("缺少必填字段：{key}"));
            None
        }
        Some(toml::Value::String(value)) if !value.trim().is_empty() => Some(value.clone()),
        Some(toml::Value::String(_)) => {
            errors.push(format!("字段 {key} 不能为空"));
            None
        }
        Some(_) => {
            errors.push(format!("字段 {key} 必须是字符串"));
            None
        }
    }
}

fn read_kind(table: &Table, errors: &mut Vec<String>) -> Option<ModuleKind> {
    match table.get("kind") {
        None => {
            errors.push("缺少必填字段：kind".to_string());
            None
        }
        Some(toml::Value::String(value)) => match value.as_str() {
            "loop" => Some(ModuleKind::Loop),
            "tool" => Some(ModuleKind::Tool),
            "model" => Some(ModuleKind::Model),
            "ui" => Some(ModuleKind::Ui),
            "memory" => {
                errors.push("Memory 类别本期预留，装配器拒绝 Memory 类别清单".to_string());
                None
            }
            other => {
                errors.push(format!("未知模块类别：{other}"));
                None
            }
        },
        Some(_) => {
            errors.push("字段 kind 必须是字符串".to_string());
            None
        }
    }
}

fn read_prompts(
    table: &Table,
    kind: Option<ModuleKind>,
    errors: &mut Vec<String>,
) -> Vec<PromptFragment> {
    let mut fragments = Vec::new();
    let Some(value) = table.get("prompts") else {
        return fragments;
    };
    let Some(items) = value.as_array() else {
        errors.push("字段 prompts 必须是数组".to_string());
        return fragments;
    };
    for (index, item) in items.iter().enumerate() {
        let Some(entry) = item.as_table() else {
            errors.push(format!("prompts[{index}] 必须是表"));
            continue;
        };
        for key in entry.keys() {
            if key != "section" && key != "text" {
                errors.push(format!("prompts[{index}] 未知字段：{key}"));
            }
        }
        let section = match entry.get("section") {
            Some(toml::Value::String(name)) => match name.as_str() {
                "policy" => Some(PromptSection::Policy),
                "protocol" => {
                    if kind == Some(ModuleKind::Loop) {
                        Some(PromptSection::Protocol)
                    } else {
                        errors.push(format!(
                            "非 Loop 模块不得声明 Protocol 段（prompts[{index}]）"
                        ));
                        None
                    }
                }
                "identity" => {
                    errors.push(format!("模块不得声明 Identity 段（prompts[{index}]）"));
                    None
                }
                "tools" => {
                    errors.push(format!("模块不得声明 Tools 段（prompts[{index}]）"));
                    None
                }
                other => {
                    errors.push(format!("prompts[{index}] 未知段落归属：{other}"));
                    None
                }
            },
            None => {
                errors.push(format!("prompts[{index}] 缺少 section"));
                None
            }
            Some(_) => {
                errors.push(format!("prompts[{index}] 的 section 必须是字符串"));
                None
            }
        };
        let text = match entry.get("text") {
            Some(toml::Value::String(value)) if !value.trim().is_empty() => Some(value.clone()),
            Some(toml::Value::String(_)) => {
                errors.push(format!("prompts[{index}] 的 text 不能为空"));
                None
            }
            None => {
                errors.push(format!("prompts[{index}] 缺少 text"));
                None
            }
            Some(_) => {
                errors.push(format!("prompts[{index}] 的 text 必须是字符串"));
                None
            }
        };
        if let (Some(section), Some(text)) = (section, text) {
            fragments.push(PromptFragment { section, text });
        }
    }
    fragments
}

fn read_tools(table: &Table, kind: Option<ModuleKind>, errors: &mut Vec<String>) -> Vec<ToolSpec> {
    let mut tools = Vec::new();
    let declared = table.contains_key("tools");
    if let Some(value) = table.get("tools") {
        let Some(items) = value.as_array() else {
            errors.push("字段 tools 必须是数组".to_string());
            return tools;
        };
        for (index, item) in items.iter().enumerate() {
            let Some(entry) = item.as_table() else {
                errors.push(format!("tools[{index}] 必须是表"));
                continue;
            };
            for key in entry.keys() {
                if !matches!(
                    key.as_str(),
                    "name"
                        | "description"
                        | "parameters"
                        | "parallel_safe"
                        | "has_side_effects"
                        | "idempotent"
                        | "requires_confirmation"
                ) {
                    errors.push(format!("tools[{index}] 未知字段：{key}"));
                }
            }
            let name = match entry.get("name") {
                Some(toml::Value::String(value)) if !value.trim().is_empty() => Some(value.clone()),
                Some(toml::Value::String(_)) => {
                    errors.push(format!("tools[{index}].name 不能为空"));
                    None
                }
                None => {
                    errors.push(format!("tools[{index}] 缺少 name"));
                    None
                }
                Some(_) => {
                    errors.push(format!("tools[{index}].name 必须是字符串"));
                    None
                }
            };
            let description = match entry.get("description") {
                Some(toml::Value::String(value)) if !value.trim().is_empty() => Some(value.clone()),
                Some(toml::Value::String(_)) => {
                    errors.push(format!("tools[{index}].description 不能为空"));
                    None
                }
                None => {
                    errors.push(format!("tools[{index}] 缺少 description"));
                    None
                }
                Some(_) => {
                    errors.push(format!("tools[{index}].description 必须是字符串"));
                    None
                }
            };
            let parameters = match entry.get("parameters") {
                Some(value) => {
                    let mut conversion_errors = Vec::new();
                    let json = toml_to_json(
                        value,
                        &format!("tools[{index}].parameters"),
                        &mut conversion_errors,
                    );
                    for conversion_error in conversion_errors {
                        errors.push(conversion_error);
                    }
                    match json {
                        Some(schema) => match validate_schema(&schema) {
                            Ok(()) => Some(schema),
                            Err(schema_errors) => {
                                for schema_error in schema_errors {
                                    errors.push(format!(
                                        "tools[{index}].parameters Schema 非法：{schema_error}"
                                    ));
                                }
                                None
                            }
                        },
                        None => None,
                    }
                }
                None => {
                    errors.push(format!("tools[{index}] 缺少 parameters"));
                    None
                }
            };
            if let (Some(name), Some(description), Some(parameters)) =
                (name, description, parameters)
            {
                let mut flag = |key: &str, fallback: bool| match entry.get(key) {
                    None => fallback,
                    Some(toml::Value::Boolean(value)) => *value,
                    Some(_) => {
                        errors.push(format!("tools[{index}].{key} 必须是布尔值"));
                        fallback
                    }
                };
                let defaults = ToolPolicy::default();
                let execution = ToolPolicy {
                    parallel_safe: flag("parallel_safe", defaults.parallel_safe),
                    has_side_effects: flag("has_side_effects", defaults.has_side_effects),
                    idempotent: flag("idempotent", defaults.idempotent),
                    requires_confirmation: flag(
                        "requires_confirmation",
                        defaults.requires_confirmation,
                    ),
                };
                tools.push(ToolSpec {
                    execution,
                    name,
                    description,
                    parameters,
                });
            }
        }
    }
    if kind == Some(ModuleKind::Tool) {
        if !declared {
            errors.push("Tool 类模块必须声明至少一个 [[tools]]".to_string());
        } else if tools.is_empty() && !errors.iter().any(|e| e.contains("tools")) {
            errors.push("Tool 类模块必须声明至少一个有效的 [[tools]]".to_string());
        }
    } else if let Some(other_kind) = kind {
        if !tools.is_empty() {
            errors.push(format!(
                "仅 Tool 类模块可以声明 tools（当前类别：{}）",
                other_kind.as_str()
            ));
        }
    }
    tools
}

fn read_dependencies(table: &Table, errors: &mut Vec<String>) -> Vec<Dependency> {
    let mut dependencies = Vec::new();
    let Some(value) = table.get("dependencies") else {
        return dependencies;
    };
    let Some(entries) = value.as_table() else {
        errors.push("字段 dependencies 必须是表（依赖标识 → 版本约束）".to_string());
        return dependencies;
    };
    for (dep_id, req) in entries {
        if dep_id.trim().is_empty() {
            errors.push("dependencies 中存在空模块标识".to_string());
            continue;
        }
        match req {
            toml::Value::String(text) => match semver::VersionReq::parse(text) {
                Ok(_) => dependencies.push(Dependency {
                    id: dep_id.clone(),
                    version_req: text.clone(),
                }),
                Err(error) => {
                    errors.push(format!("依赖 {dep_id} 的版本约束非法：{error}"));
                }
            },
            _ => errors.push(format!("依赖 {dep_id} 的版本约束必须是字符串")),
        }
    }
    dependencies
}

fn read_string_array(table: &Table, key: &str, errors: &mut Vec<String>) -> Vec<String> {
    let mut result = Vec::new();
    let Some(value) = table.get(key) else {
        return result;
    };
    let Some(items) = value.as_array() else {
        errors.push(format!("字段 {key} 必须是字符串数组"));
        return result;
    };
    for item in items {
        match item {
            toml::Value::String(text) if !text.trim().is_empty() => result.push(text.clone()),
            toml::Value::String(_) => errors.push(format!("字段 {key} 不能包含空字符串")),
            _ => errors.push(format!("字段 {key} 的元素必须是字符串")),
        }
    }
    result
}

fn read_loop_config(
    table: &Table,
    kind: Option<ModuleKind>,
    errors: &mut Vec<String>,
) -> Option<LoopConfig> {
    match kind {
        Some(ModuleKind::Loop) => {}
        Some(_) => {
            if table.contains_key("loop") {
                errors.push("非 Loop 模块不得声明 [loop]".to_string());
            }
            return None;
        }
        None => return None,
    }
    let Some(value) = table.get("loop") else {
        errors.push("Loop 类模块必须声明 [loop]".to_string());
        return None;
    };
    let Some(entry) = value.as_table() else {
        errors.push("字段 loop 必须是表".to_string());
        return None;
    };
    for key in entry.keys() {
        if !matches!(
            key.as_str(),
            "max_model_calls"
                | "max_tool_rounds"
                | "require_final_answer"
                | "max_tool_output_tokens"
                | "tool_timeout_ms"
                | "max_parallel_tools"
        ) {
            errors.push(format!("loop 存在未知字段：{key}"));
        }
    }
    let before = errors.len();
    let mut number = |key: &str| {
        entry
            .get(key)
            .and_then(toml::Value::as_integer)
            .and_then(|n| u32::try_from(n).ok())
            .unwrap_or_else(|| {
                errors.push(format!("loop.{key} 必须是非负整数"));
                0
            })
    };
    let config = LoopConfig {
        max_model_calls: number("max_model_calls"),
        max_tool_rounds: number("max_tool_rounds"),
        max_tool_output_tokens: number("max_tool_output_tokens"),
        tool_timeout_ms: number("tool_timeout_ms"),
        max_parallel_tools: number("max_parallel_tools"),
        require_final_answer: entry
            .get("require_final_answer")
            .and_then(toml::Value::as_bool)
            .unwrap_or_else(|| {
                errors.push("loop.require_final_answer 必须是布尔值".into());
                false
            }),
    };
    if errors.len() == before {
        if let Err(error) = config.validate() {
            errors.push(error);
        }
    }
    Some(config)
}

fn read_model_config(
    table: &Table,
    kind: Option<ModuleKind>,
    errors: &mut Vec<String>,
) -> Option<ModelConfig> {
    match kind {
        Some(ModuleKind::Model) => {}
        Some(_) => {
            if table.contains_key("model") {
                errors.push("非 Model 模块不得声明 [model]".to_string());
            }
            return None;
        }
        None => return None,
    }
    let Some(value) = table.get("model") else {
        errors.push("Model 类模块必须声明 [model]".to_string());
        return None;
    };
    let Some(entry) = value.as_table() else {
        errors.push("字段 model 必须是表".to_string());
        return None;
    };
    for key in entry.keys() {
        if !matches!(
            key.as_str(),
            "protocols" | "credential" | "supports_function_calling" | "supports_streaming"
        ) {
            errors.push(format!("model 存在未知字段：{key}"));
        }
    }
    let protocols = match entry.get("protocols") {
        Some(toml::Value::Array(items)) if !items.is_empty() => {
            let mut result = Vec::new();
            for item in items {
                match item {
                    toml::Value::String(text) if !text.trim().is_empty() => {
                        result.push(text.clone())
                    }
                    toml::Value::String(_) => {
                        errors.push("model.protocols 不能包含空字符串".to_string())
                    }
                    _ => errors.push("model.protocols 的元素必须是字符串".to_string()),
                }
            }
            Some(result)
        }
        Some(toml::Value::Array(_)) => {
            errors.push("model.protocols 不能为空".to_string());
            None
        }
        None => {
            errors.push("model 缺少 protocols".to_string());
            None
        }
        Some(_) => {
            errors.push("model.protocols 必须是字符串数组".to_string());
            None
        }
    };
    let credential = read_model_string(entry, "credential", errors);
    let supports_function_calling = match entry.get("supports_function_calling") {
        Some(toml::Value::Boolean(value)) => Some(*value),
        None => {
            errors.push("model 缺少 supports_function_calling".to_string());
            None
        }
        Some(_) => {
            errors.push("model.supports_function_calling 必须是布尔值".to_string());
            None
        }
    };
    let supports_streaming = match entry.get("supports_streaming") {
        Some(toml::Value::Boolean(value)) => Some(*value),
        None => {
            errors.push("model 缺少 supports_streaming".to_string());
            None
        }
        Some(_) => {
            errors.push("model.supports_streaming 必须是布尔值".to_string());
            None
        }
    };
    match (
        protocols,
        credential,
        supports_function_calling,
        supports_streaming,
    ) {
        (
            Some(protocols),
            Some(credential),
            Some(supports_function_calling),
            Some(supports_streaming),
        ) => Some(ModelConfig {
            protocols,
            credential,
            supports_function_calling,
            supports_streaming,
        }),
        _ => None,
    }
}

fn read_model_string(entry: &Table, key: &str, errors: &mut Vec<String>) -> Option<String> {
    match entry.get(key) {
        Some(toml::Value::String(value)) if !value.trim().is_empty() => Some(value.clone()),
        Some(toml::Value::String(_)) => {
            errors.push(format!("model.{key} 不能为空"));
            None
        }
        None => {
            errors.push(format!("model 缺少 {key}"));
            None
        }
        Some(_) => {
            errors.push(format!("model.{key} 必须是字符串"));
            None
        }
    }
}

/// TOML 值转 Json：浮点数一律报错（数值仅允许整数或字符串）。
pub fn toml_to_json(value: &toml::Value, path: &str, errors: &mut Vec<String>) -> Option<Json> {
    match value {
        toml::Value::String(text) => Some(Json::Str(text.clone())),
        toml::Value::Integer(number) => Some(Json::Int(*number)),
        toml::Value::Boolean(flag) => Some(Json::Bool(*flag)),
        toml::Value::Float(number) => {
            errors.push(format!(
                "{path} 出现浮点数 {number}：数值仅允许整数或字符串"
            ));
            None
        }
        toml::Value::Datetime(datetime) => {
            errors.push(format!("{path} 使用了不支持的日期时间类型：{datetime}"));
            None
        }
        toml::Value::Array(items) => {
            let mut converted = Vec::new();
            for (index, item) in items.iter().enumerate() {
                if let Some(json) = toml_to_json(item, &format!("{path}[{index}]"), errors) {
                    converted.push(json);
                }
            }
            Some(Json::Array(converted))
        }
        toml::Value::Table(entries) => {
            let mut converted = Vec::new();
            for (key, item) in entries {
                if let Some(json) = toml_to_json(item, &format!("{path}.{key}"), errors) {
                    converted.push((key.clone(), json));
                }
            }
            Some(Json::Object(converted))
        }
    }
}

/// 读取含代码模块 Cargo.toml 的包名与版本，用于“清单版本与 Cargo.toml 一致”校验。
pub fn parse_cargo_package(text: &str) -> Result<(String, String), String> {
    let root: toml::Value = text
        .parse()
        .map_err(|error| format!("Cargo.toml 语法错误：{error}"))?;
    let package = root
        .get("package")
        .and_then(toml::Value::as_table)
        .ok_or_else(|| "Cargo.toml 缺少 [package]".to_string())?;
    let name = package
        .get("name")
        .and_then(toml::Value::as_str)
        .ok_or_else(|| "Cargo.toml 缺少 package.name".to_string())?
        .to_string();
    let version = package
        .get("version")
        .and_then(toml::Value::as_str)
        .ok_or_else(|| "Cargo.toml 缺少 package.version".to_string())?
        .to_string();
    Ok((name, version))
}

#[cfg(test)]
mod tests {
    use super::*;

    const TOOL_MANIFEST: &str = r#"
id = "tool-demo"
version = "0.1.0"
kind = "tool"
description = "演示工具"
permissions = ["fs.sandbox.read"]
conflicts = ["tool-other"]
"#;

    #[test]
    fn rejects_tool_manifest_without_tools() {
        let errors = parse_manifest(TOOL_MANIFEST).unwrap_err();
        assert!(errors.iter().any(|error| error.contains("tools")));
    }

    #[test]
    fn parses_valid_tool_manifest() {
        let manifest = parse_manifest(
            r#"
id = "tool-demo"
version = "0.1.0"
kind = "tool"
description = "演示工具"
permissions = ["fs.sandbox.read"]

[[prompts]]
section = "policy"
text = "只读访问沙箱。"

[[tools]]
name = "read_file"
description = "读取文件"
parameters = { type = "object", properties = { path = { type = "string" } }, required = ["path"], additionalProperties = false }
"#,
        )
        .unwrap();
        assert_eq!(manifest.id, "tool-demo");
        assert_eq!(manifest.kind, ModuleKind::Tool);
        assert_eq!(manifest.tools.len(), 1);
        assert_eq!(manifest.prompts.len(), 1);
    }

    #[test]
    fn rejects_float_in_schema() {
        let errors = parse_manifest(
            r#"
id = "tool-demo"
version = "0.1.0"
kind = "tool"
description = "演示工具"

[[tools]]
name = "x"
description = "x"
parameters = { type = "object", properties = { n = { type = "integer", minimum = 1.5 } } }
"#,
        )
        .unwrap_err();
        assert!(errors.iter().any(|error| error.contains("浮点")));
    }

    #[test]
    fn rejects_protocol_section_for_non_loop() {
        let errors = parse_manifest(
            r#"
id = "tool-demo"
version = "0.1.0"
kind = "tool"
description = "演示工具"

[[prompts]]
section = "protocol"
text = "非法"

[[tools]]
name = "x"
description = "x"
parameters = { type = "object" }
"#,
        )
        .unwrap_err();
        assert!(errors.iter().any(|error| error.contains("Protocol")));
    }

    #[test]
    fn rejects_memory_kind() {
        let errors = parse_manifest(
            r#"
id = "memory-demo"
version = "0.1.0"
kind = "memory"
description = "预留"
"#,
        )
        .unwrap_err();
        assert!(errors.iter().any(|error| error.contains("Memory")));
    }

    #[test]
    fn rejects_unsafe_or_malformed_loop_policies() {
        let valid = include_str!("../../loops/loop-react/module.toml");
        for (key, replacement) in [
            ("max_model_calls = 9", "max_model_calls = 8"),
            ("max_tool_rounds = 8", "max_tool_rounds = -1"),
            ("tool_timeout_ms = 60000", "tool_timeout_ms = 0"),
            ("max_parallel_tools = 4", "max_parallel_tools = 0"),
            (
                "max_tool_output_tokens = 2000",
                "max_tool_output_tokens = 0",
            ),
            ("require_final_answer = true", "require_final_answer = 1"),
        ] {
            assert!(
                parse_manifest(&valid.replace(key, replacement)).is_err(),
                "{key}"
            );
        }
        let tool = include_str!("../../tools/tool-echo/module.toml");
        assert!(
            parse_manifest(&tool.replace("parallel_safe = true", "parallel_safe = 1")).is_err()
        );
    }

    #[test]
    fn parses_loop_and_model_manifests() {
        let loop_manifest = parse_manifest(
            r#"
id = "loop-demo"
version = "0.1.0"
kind = "loop"
description = "演示循环"

[[prompts]]
section = "protocol"
text = "ReAct"

[loop]
max_model_calls = 4
max_tool_rounds = 3
require_final_answer = true
max_tool_output_tokens = 2000
tool_timeout_ms = 60000
max_parallel_tools = 4
"#,
        )
        .unwrap();
        assert_eq!(loop_manifest.loop_config.unwrap().max_model_calls, 4);

        let model_manifest = parse_manifest(
            r#"
id = "model-demo"
version = "0.1.0"
kind = "model"
description = "演示模型"

[model]
protocols = ["openai", "anthropic", "gemini"]
credential = "api_key"
supports_function_calling = true
supports_streaming = true
"#,
        )
        .unwrap();
        assert_eq!(
            model_manifest.model_config.unwrap().protocols,
            vec![
                "openai".to_string(),
                "anthropic".to_string(),
                "gemini".to_string()
            ]
        );
    }
}
