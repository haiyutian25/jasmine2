use crate::json::Json;
use crate::manifest::ToolSpec;
use crate::schema::validate_schema;
use sha2::{Digest, Sha256};

/// 产物格式版本：运行时据此判断兼容性。
pub const FORMAT_VERSION: u32 = 1;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModuleRef {
    pub id: String,
    pub version: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LoopDeclaration {
    pub max_iterations: u32,
    pub termination: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModelDeclaration {
    pub protocols: Vec<String>,
    pub credential: String,
    pub supports_function_calling: bool,
    pub supports_streaming: bool,
}

/// 装配产物：预览页与运行时消费的唯一事实源。
/// 字段以显式有序结构承载，规范化 JSON 键序由 Json 类型保证。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Artifact {
    pub format_version: u32,
    pub assembler_version: String,
    pub modules: Vec<ModuleRef>,
    pub loop_decl: LoopDeclaration,
    pub model_decl: Option<ModelDeclaration>,
    pub prompt: String,
    pub tools: Vec<ToolSpec>,
    pub permissions: Vec<String>,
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
            (
                "loop",
                Json::obj([
                    (
                        "max_iterations",
                        Json::int(self.loop_decl.max_iterations as i64),
                    ),
                    ("termination", Json::str(&self.loop_decl.termination)),
                ]),
            ),
            (
                "model",
                match &self.model_decl {
                    Some(model) => Json::obj([
                        (
                            "protocols",
                            Json::Array(
                                model.protocols.iter().map(|p| Json::str(p)).collect(),
                            ),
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
            ("prompt", Json::str(&self.prompt)),
            (
                "tools",
                Json::Array(self.tools.iter().map(ToolSpec::to_json).collect()),
            ),
            (
                "permissions",
                Json::Array(self.permissions.iter().map(Json::str).collect()),
            ),
            ("fingerprint", Json::str(&self.fingerprint)),
        ])
    }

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
            "loop",
            "model",
            "prompt",
            "tools",
            "permissions",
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

        let loop_json = json.get("loop").ok_or_else(|| "缺少 loop".to_string())?;
        let loop_decl = LoopDeclaration {
            max_iterations: loop_json
                .get("max_iterations")
                .and_then(Json::as_i64)
                .and_then(|value| u32::try_from(value).ok())
                .ok_or_else(|| "loop.max_iterations 必须是正整数".to_string())?,
            termination: loop_json
                .get("termination")
                .and_then(Json::as_str)
                .ok_or_else(|| "loop.termination 必须是字符串".to_string())?
                .to_string(),
        };

        let model_decl = match json.get("model") {
            Some(Json::Null) | None => None,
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

        let prompt = json
            .get("prompt")
            .and_then(Json::as_str)
            .ok_or_else(|| "prompt 必须是字符串".to_string())?
            .to_string();

        let tools = json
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

        let permissions = json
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
            loop_decl,
            model_decl,
            prompt,
            tools,
            permissions,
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
        ])
    }

    pub fn from_json(json: &Json) -> Result<ToolSpec, String> {
        Ok(ToolSpec {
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
            loop_decl: LoopDeclaration {
                max_iterations: 4,
                termination: "无工具调用时结束".to_string(),
            },
            model_decl: None,
            prompt: "提示词".to_string(),
            tools: vec![ToolSpec {
                name: "read_file".to_string(),
                description: "读取文件".to_string(),
                parameters: Json::parse(
                    r#"{"type":"object","properties":{"path":{"type":"string"}},"required":["path"]}"#,
                )
                .unwrap(),
            }],
            permissions: vec!["fs.sandbox.read".to_string()],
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
        artifact.prompt.push('!');
        assert!(artifact.verify_fingerprint().is_err());
    }
}
