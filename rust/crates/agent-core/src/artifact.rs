use crate::json::Json;
pub use crate::manifest::{LoopConfig as LoopDeclaration, ModelConfig as ModelDeclaration};
use crate::manifest::{ToolPolicy, ToolSpec};
use crate::schema::validate_schema;
use sha2::{Digest, Sha256};

/// 产物格式版本：运行时据此判断兼容性。
pub const FORMAT_VERSION: u32 = 2;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModuleRef {
    pub id: String,
    pub version: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RuntimeContract {
    pub loop_decl: LoopDeclaration,
    pub model_decl: Option<ModelDeclaration>,
    pub tools: Vec<ToolSpec>,
    pub permissions: Vec<String>,
}

/// 自然语言片段与运行策略分开保存，普通会话无需读取这些文本。
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PromptPack {
    pub instructions: String,
    pub open_ui: Option<String>,
}

/// 装配产物：预览页与运行时消费的唯一事实源。
/// 字段以显式有序结构承载，规范化 JSON 键序由 Json 类型保证。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Artifact {
    pub format_version: u32,
    pub assembler_version: String,
    pub modules: Vec<ModuleRef>,
    pub runtime: RuntimeContract,
    pub prompt_pack: PromptPack,
    pub fingerprint: String,
}

impl Artifact {
    pub fn to_json(&self) -> Json {
        Json::obj([
            ("format_version", Json::int(self.format_version as i64)),
            ("assembler_version", Json::str(&self.assembler_version)),
            (
                "modules",
                Json::Array(
                    self.modules
                        .iter()
                        .map(|module| {
                            Json::obj([
                                ("id", Json::str(&module.id)),
                                ("version", Json::str(&module.version)),
                            ])
                        })
                        .collect(),
                ),
            ),
            ("runtime", self.runtime.to_json()),
            (
                "prompt_pack",
                Json::obj([
                    ("instructions", Json::str(&self.prompt_pack.instructions)),
                    (
                        "open_ui",
                        self.prompt_pack
                            .open_ui
                            .as_ref()
                            .map(Json::str)
                            .unwrap_or(Json::Null),
                    ),
                ]),
            ),
            ("fingerprint", Json::str(&self.fingerprint)),
        ])
    }
}

impl RuntimeContract {
    fn to_json(&self) -> Json {
        let policy = &self.loop_decl;
        Json::obj([
            (
                "loop",
                Json::obj([
                    ("max_model_calls", Json::int(policy.max_model_calls.into())),
                    ("max_tool_rounds", Json::int(policy.max_tool_rounds.into())),
                    (
                        "require_final_answer",
                        Json::Bool(policy.require_final_answer),
                    ),
                    (
                        "max_tool_output_tokens",
                        Json::int(policy.max_tool_output_tokens.into()),
                    ),
                    ("tool_timeout_ms", Json::int(policy.tool_timeout_ms.into())),
                    (
                        "max_parallel_tools",
                        Json::int(policy.max_parallel_tools.into()),
                    ),
                ]),
            ),
            (
                "model",
                match &self.model_decl {
                    Some(model) => Json::obj([
                        (
                            "protocols",
                            Json::Array(model.protocols.iter().map(Json::str).collect()),
                        ),
                        ("credential", Json::str(&model.credential)),
                        (
                            "supports_function_calling",
                            Json::Bool(model.supports_function_calling),
                        ),
                        ("supports_streaming", Json::Bool(model.supports_streaming)),
                    ]),
                    None => Json::Null,
                },
            ),
            (
                "tools",
                Json::Array(self.tools.iter().map(ToolSpec::to_json).collect()),
            ),
            (
                "permissions",
                Json::Array(self.permissions.iter().map(Json::str).collect()),
            ),
        ])
    }
}

fn flag(json: &Json, key: &str) -> Result<bool, String> {
    json.get(key)
        .and_then(Json::as_bool)
        .ok_or_else(|| format!("{key} 必须是布尔值"))
}

impl Artifact {
    /// 剔除指纹字段后的规范化 JSON 字节：指纹计算口径的唯一来源。
    pub fn canonical_bytes_without_fingerprint(&self) -> Vec<u8> {
        let mut json = self.to_json();
        if let Json::Object(entries) = &mut json {
            entries.retain(|(key, _)| key != "fingerprint");
        }
        json.canonical_string().into_bytes()
    }

    pub fn canonical_bytes(&self) -> Vec<u8> {
        self.to_json().canonical_string().into_bytes()
    }

    pub fn compute_fingerprint(&self) -> String {
        let mut hasher = Sha256::new();
        hasher.update(self.canonical_bytes_without_fingerprint());
        let digest = hasher.finalize();
        let mut out = String::with_capacity(digest.len() * 2);
        for byte in digest {
            out.push_str(&format!("{byte:02x}"));
        }
        out
    }

    pub fn finalize(mut self) -> Self {
        self.fingerprint = self.compute_fingerprint();
        self
    }

    /// 指纹复算：解析 → 剔除指纹字段 → 规范化 → SHA-256 → 与产物内指纹比对。
    pub fn verify_fingerprint(&self) -> Result<(), String> {
        let expected = self.compute_fingerprint();
        if self.fingerprint == expected {
            Ok(())
        } else {
            Err(format!(
                "装配指纹不一致：产物内 {}，复算 {}",
                self.fingerprint, expected
            ))
        }
    }

    pub fn parse_str(text: &str) -> Result<Artifact, String> {
        let json = Json::parse(text).map_err(|error| error.to_string())?;
        Artifact::from_json(&json)
    }

    pub fn parse_bytes(bytes: &[u8]) -> Result<Artifact, String> {
        let text =
            std::str::from_utf8(bytes).map_err(|error| format!("产物不是 UTF-8：{error}"))?;
        Artifact::parse_str(text)
    }

    pub fn from_json(json: &Json) -> Result<Artifact, String> {
        let entries = json
            .as_object()
            .ok_or_else(|| "产物根节点必须是对象".to_string())?;
        const REQUIRED: &[&str] = &[
            "format_version",
            "assembler_version",
            "modules",
            "runtime",
            "prompt_pack",
            "fingerprint",
        ];
        for key in entries.iter().map(|(key, _)| key.as_str()) {
            if !REQUIRED.contains(&key) {
                return Err(format!("产物包含未知字段：{key}"));
            }
        }
        for key in REQUIRED {
            if !entries.iter().any(|(entry_key, _)| entry_key == key) {
                return Err(format!("产物缺少字段：{key}"));
            }
        }

        let format_version = json
            .get("format_version")
            .and_then(Json::as_i64)
            .and_then(|value| u32::try_from(value).ok())
            .ok_or_else(|| "format_version 必须是非负整数".to_string())?;
        let assembler_version = json
            .get("assembler_version")
            .and_then(Json::as_str)
            .ok_or_else(|| "assembler_version 必须是字符串".to_string())?
            .to_string();

        let modules = json
            .get("modules")
            .and_then(Json::as_array)
            .ok_or_else(|| "modules 必须是数组".to_string())?
            .iter()
            .map(|item| {
                Ok(ModuleRef {
                    id: item
                        .get("id")
                        .and_then(Json::as_str)
                        .ok_or_else(|| "modules[].id 必须是字符串".to_string())?
                        .to_string(),
                    version: item
                        .get("version")
                        .and_then(Json::as_str)
                        .ok_or_else(|| "modules[].version 必须是字符串".to_string())?
                        .to_string(),
                })
            })
            .collect::<Result<Vec<_>, String>>()?;

        let runtime = json.get("runtime").ok_or("缺少 runtime")?;
        let loop_json = runtime.get("loop").ok_or("缺少 runtime.loop")?;
        let number = |key: &str| {
            loop_json
                .get(key)
                .and_then(Json::as_i64)
                .and_then(|v| u32::try_from(v).ok())
                .ok_or_else(|| format!("loop.{key} 必须是非负整数"))
        };
        let loop_decl = LoopDeclaration {
            max_model_calls: number("max_model_calls")?,
            max_tool_rounds: number("max_tool_rounds")?,
            require_final_answer: flag(loop_json, "require_final_answer")?,
            max_tool_output_tokens: number("max_tool_output_tokens")?,
            tool_timeout_ms: number("tool_timeout_ms")?,
            max_parallel_tools: number("max_parallel_tools")?,
        };
        loop_decl.validate()?;

        let model_decl = match runtime.get("model") {
            Some(Json::Null) => None,
            None => return Err("缺少 runtime.model".into()),
            Some(model_json) => Some(ModelDeclaration {
                protocols: model_json
                    .get("protocols")
                    .and_then(Json::as_array)
                    .ok_or_else(|| "model.protocols 必须是字符串数组".to_string())?
                    .iter()
                    .map(|item| {
                        item.as_str()
                            .map(str::to_string)
                            .ok_or_else(|| "model.protocols 元素必须是字符串".to_string())
                    })
                    .collect::<Result<Vec<_>, String>>()?,
                credential: model_json
                    .get("credential")
                    .and_then(Json::as_str)
                    .ok_or_else(|| "model.credential 必须是字符串".to_string())?
                    .to_string(),
                supports_function_calling: model_json
                    .get("supports_function_calling")
                    .and_then(Json::as_bool)
                    .ok_or_else(|| "model.supports_function_calling 必须是布尔值".to_string())?,
                supports_streaming: model_json
                    .get("supports_streaming")
                    .and_then(Json::as_bool)
                    .ok_or_else(|| "model.supports_streaming 必须是布尔值".to_string())?,
            }),
        };

        let pack = json.get("prompt_pack").ok_or("缺少 prompt_pack")?;
        let prompt_pack = PromptPack {
            instructions: pack
                .get("instructions")
                .and_then(Json::as_str)
                .ok_or("prompt_pack.instructions 必须是字符串")?
                .to_string(),
            open_ui: match pack.get("open_ui") {
                Some(Json::Null) => None,
                Some(Json::Str(text)) if !text.trim().is_empty() => Some(text.clone()),
                _ => return Err("prompt_pack.open_ui 必须是非空字符串或 null".into()),
            },
        };

        let tools = runtime
            .get("tools")
            .and_then(Json::as_array)
            .ok_or_else(|| "tools 必须是数组".to_string())?
            .iter()
            .map(|item| {
                let spec = ToolSpec::from_json(item)?;
                validate_schema(&spec.parameters).map_err(|errors| {
                    format!(
                        "工具 {} 的参数 Schema 非法：{}",
                        spec.name,
                        errors.join("；")
                    )
                })?;
                Ok(spec)
            })
            .collect::<Result<Vec<_>, String>>()?;

        let permissions = runtime
            .get("permissions")
            .and_then(Json::as_array)
            .ok_or_else(|| "permissions 必须是字符串数组".to_string())?
            .iter()
            .map(|item| {
                item.as_str()
                    .map(str::to_string)
                    .ok_or_else(|| "permissions 元素必须是字符串".to_string())
            })
            .collect::<Result<Vec<_>, String>>()?;

        let fingerprint = json
            .get("fingerprint")
            .and_then(Json::as_str)
            .ok_or_else(|| "fingerprint 必须是字符串".to_string())?
            .to_string();

        Ok(Artifact {
            format_version,
            assembler_version,
            modules,
            runtime: RuntimeContract {
                loop_decl,
                model_decl,
                tools,
                permissions,
            },
            prompt_pack,
            fingerprint,
        })
    }
}

impl ToolSpec {
    pub fn to_json(&self) -> Json {
        Json::obj([
            ("name", Json::str(&self.name)),
            ("description", Json::str(&self.description)),
            ("parameters", self.parameters.clone()),
            (
                "execution",
                Json::obj([
                    ("parallel_safe", Json::Bool(self.execution.parallel_safe)),
                    (
                        "has_side_effects",
                        Json::Bool(self.execution.has_side_effects),
                    ),
                    ("idempotent", Json::Bool(self.execution.idempotent)),
                    (
                        "requires_confirmation",
                        Json::Bool(self.execution.requires_confirmation),
                    ),
                ]),
            ),
        ])
    }

    pub fn from_json(json: &Json) -> Result<ToolSpec, String> {
        let policy = json.get("execution").ok_or("tools[].execution 缺失")?;
        Ok(ToolSpec {
            execution: ToolPolicy {
                parallel_safe: flag(policy, "parallel_safe")?,
                has_side_effects: flag(policy, "has_side_effects")?,
                idempotent: flag(policy, "idempotent")?,
                requires_confirmation: flag(policy, "requires_confirmation")?,
            },
            name: json
                .get("name")
                .and_then(Json::as_str)
                .ok_or_else(|| "tools[].name 必须是字符串".to_string())?
                .to_string(),
            description: json
                .get("description")
                .and_then(Json::as_str)
                .ok_or_else(|| "tools[].description 必须是字符串".to_string())?
                .to_string(),
            parameters: json
                .get("parameters")
                .ok_or_else(|| "tools[].parameters 缺失".to_string())?
                .clone(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_artifact() -> Artifact {
        Artifact {
            format_version: FORMAT_VERSION,
            assembler_version: "0.1.0".to_string(),
            modules: vec![ModuleRef {
                id: "loop-react".to_string(),
                version: "0.1.0".to_string(),
            }],
            prompt_pack: PromptPack {
                instructions: "提示词".into(),
                open_ui: None,
            },
            runtime: RuntimeContract {
                loop_decl: LoopDeclaration {
                    max_model_calls: 4,
                    max_tool_rounds: 3,
                    require_final_answer: true,
                    max_tool_output_tokens: 2000,
                    tool_timeout_ms: 60000,
                    max_parallel_tools: 4,
                },
                model_decl: None,
                tools: vec![ToolSpec {
                    execution: ToolPolicy::default(),
                    name: "read_file".to_string(),
                    description: "读取文件".to_string(),
                    parameters: Json::parse(
                        r#"{"type":"object","properties":{"path":{"type":"string"}},"required":["path"]}"#,
                    ).unwrap(),
                }],
                permissions: vec!["fs.sandbox.read".to_string()],
            },
            fingerprint: String::new(),
        }
        .finalize()
    }

    #[test]
    fn round_trip_and_byte_stability() {
        let artifact = sample_artifact();
        let text = artifact.to_json().canonical_string();
        let parsed = Artifact::parse_str(&text).unwrap();
        assert_eq!(artifact, parsed);
        assert_eq!(parsed.canonical_bytes(), text.as_bytes());
        assert!(parsed.verify_fingerprint().is_ok());
    }

    #[test]
    fn tampered_fingerprint_detected() {
        let mut artifact = sample_artifact();
        let mut changed_policy = artifact.clone();
        changed_policy.runtime.tools[0]
            .execution
            .requires_confirmation = true;
        assert!(changed_policy.verify_fingerprint().is_err());
        artifact.prompt_pack.instructions.push('!');
        assert!(artifact.verify_fingerprint().is_err());
    }
}
