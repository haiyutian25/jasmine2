//! 思考强度档位表：按供应商/协议给出可选档位，并按各家线上字段注入请求体。
//!
//! DeepSeek 官方支持档位（OpenAI / Anthropic 格式一致）：`none`（关闭）、`low`、`high`、`max`，
//! 默认 `high`。OpenAI 兼容格式写 `thinking.type` + `reasoning_effort`，Anthropic 格式写
//! `thinking.type` + `output_config.effort`。其余协议/供应商按其对应字段注入。

use agent_models::{
    CustomModel, ThinkingOverrides, can_disable_thinking, clamp_effort_to_supported,
    fallback_reasoning_effort, resolve_default_effort, resolve_reasoning_settings,
    resolve_supported_efforts,
};
use agent_protocol::ProviderProtocol;
use serde_json::{Value, json};

/// 单个思考强度选项（value 为线上规范值，label 为中文展示名）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReasoningEffortOption {
    pub value: String,
    pub label: String,
}

impl ReasoningEffortOption {
    fn new(value: &str, label: &str) -> Self {
        Self {
            value: value.to_string(),
            label: label.to_string(),
        }
    }
}

/// 某个供应商/协议对应的思考强度档位表。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReasoningEffortTable {
    /// 识别出的供应商标识（`deepseek` / `openai` / `anthropic` / `gemini` / `generic`）。
    pub provider: String,
    pub default_value: String,
    pub options: Vec<ReasoningEffortOption>,
}

impl ReasoningEffortTable {
    fn empty(provider: &str) -> Self {
        Self {
            provider: provider.to_string(),
            default_value: String::new(),
            options: Vec::new(),
        }
    }

    pub fn contains(&self, value: &str) -> bool {
        self.options.iter().any(|option| option.value == value)
    }
}

/// 供应商识别：先按 base_url / 模型名识别 DeepSeek（其兼容 OpenAI 与 Anthropic 两种格式），
/// 再按协议与模型名识别 OpenAI / Anthropic / Gemini；未知端点不提供档位。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReasoningProvider {
    DeepSeek,
    OpenAi,
    Anthropic,
    Gemini,
    Generic,
}

impl ReasoningProvider {
    pub fn id(self) -> &'static str {
        match self {
            Self::DeepSeek => "deepseek",
            Self::OpenAi => "openai",
            Self::Anthropic => "anthropic",
            Self::Gemini => "gemini",
            Self::Generic => "generic",
        }
    }

    pub fn detect(protocol: ProviderProtocol, base_url: &str, model: &str) -> Self {
        let base = base_url.trim().to_ascii_lowercase();
        let model = model.trim().to_ascii_lowercase();
        if base.contains("deepseek") || model.starts_with("deepseek") {
            return Self::DeepSeek;
        }
        match protocol {
            ProviderProtocol::Anthropic => Self::Anthropic,
            ProviderProtocol::Gemini => Self::Gemini,
            ProviderProtocol::OpenAi => {
                if base.contains("openai.com")
                    || model.starts_with("gpt-")
                    || model.starts_with("chatgpt-")
                    || model.starts_with("o1")
                    || model.starts_with("o3")
                    || model.starts_with("o4")
                {
                    Self::OpenAi
                } else {
                    Self::Generic
                }
            }
        }
    }

    fn table_for(self, protocol: ProviderProtocol) -> ReasoningEffortTable {
        match (self, protocol) {
            (Self::DeepSeek, ProviderProtocol::OpenAi | ProviderProtocol::Anthropic) => {
                ReasoningEffortTable {
                    provider: self.id().to_string(),
                    default_value: "high".to_string(),
                    options: vec![
                        ReasoningEffortOption::new("none", "none"),
                        ReasoningEffortOption::new("low", "low"),
                        ReasoningEffortOption::new("high", "high"),
                        ReasoningEffortOption::new("max", "max"),
                    ],
                }
            }
            (Self::DeepSeek, ProviderProtocol::Gemini) => ReasoningEffortTable::empty(self.id()),
            (Self::OpenAi, ProviderProtocol::OpenAi) => ReasoningEffortTable {
                provider: self.id().to_string(),
                default_value: "medium".to_string(),
                options: vec![
                    ReasoningEffortOption::new("minimal", "minimal"),
                    ReasoningEffortOption::new("low", "low"),
                    ReasoningEffortOption::new("medium", "medium"),
                    ReasoningEffortOption::new("high", "high"),
                ],
            },
            (Self::Anthropic, ProviderProtocol::Anthropic) => ReasoningEffortTable {
                provider: self.id().to_string(),
                default_value: "high".to_string(),
                options: vec![
                    ReasoningEffortOption::new("low", "low"),
                    ReasoningEffortOption::new("medium", "medium"),
                    ReasoningEffortOption::new("high", "high"),
                    ReasoningEffortOption::new("max", "max"),
                ],
            },
            (Self::Gemini, ProviderProtocol::Gemini) => ReasoningEffortTable {
                provider: self.id().to_string(),
                default_value: "high".to_string(),
                options: vec![
                    ReasoningEffortOption::new("low", "low"),
                    ReasoningEffortOption::new("high", "high"),
                ],
            },
            _ => ReasoningEffortTable::empty(self.id()),
        }
    }
}

/// 按协议 + base_url + 模型名查表：返回该配置下可选的思考强度档位。
pub fn table_for(protocol: &str, base_url: &str, model: &str) -> ReasoningEffortTable {
    let parsed = ProviderProtocol::parse(protocol).unwrap_or_default();
    let provider = ReasoningProvider::detect(parsed, base_url, model);
    provider.table_for(parsed)
}

/// 按模型配置（`models.json` 中的自定义模型能力）生成档位表：
/// - `supportsReasoning` 不为 `true` 时不提供档位；
/// - `reasoning.supportedEfforts` 非空时以它作为可选档位与默认档位来源；
/// - 未配置时退回按供应商/协议识别的目录档位，并按 `onlyReasoning` / `canDisableThinking`
///   去掉不可关闭思考的 `none` 选项。
pub fn table_for_model(
    protocol: &str,
    base_url: &str,
    model: &str,
    config: Option<&CustomModel>,
) -> ReasoningEffortTable {
    let parsed = ProviderProtocol::parse(protocol).unwrap_or_default();
    let provider = ReasoningProvider::detect(parsed, base_url, model);
    let base = provider.table_for(parsed);
    let Some(config) = config else {
        return base;
    };
    if config.supports_reasoning != Some(true) {
        return ReasoningEffortTable::empty(provider.id());
    }
    if let Some(supported) = resolve_supported_efforts(config) {
        let allow_disable = can_disable_thinking(config);
        let supported: Vec<String> = supported
            .into_iter()
            .filter(|value| value != "none" || allow_disable)
            .collect();
        if supported.is_empty() {
            return ReasoningEffortTable::empty(provider.id());
        }
        let options: Vec<ReasoningEffortOption> = supported
            .iter()
            .map(|value| ReasoningEffortOption::new(value, value))
            .collect();
        let default_value = resolve_default_effort(config)
            .and_then(|value| clamp_effort_to_supported(Some(&value), Some(&supported)))
            .filter(|value| value != "none" || allow_disable)
            .unwrap_or_else(|| fallback_reasoning_effort(config));
        return ReasoningEffortTable {
            provider: base.provider,
            default_value,
            options,
        };
    }
    let mut table = base;
    if !can_disable_thinking(config) {
        table.options.retain(|option| option.value != "none");
    }
    if let Some(default_effort) = resolve_default_effort(config) {
        if table.contains(&default_effort) {
            table.default_value = default_effort;
        } else {
            let values: Vec<String> = table
                .options
                .iter()
                .map(|option| option.value.clone())
                .collect();
            if let Some(clamped) = clamp_effort_to_supported(Some(&default_effort), Some(&values)) {
                if table.contains(&clamped) {
                    table.default_value = clamped;
                }
            }
        }
    }
    if table.default_value.is_empty() || table.default_value == "none" {
        table.default_value = table
            .options
            .iter()
            .find(|option| option.value != "none")
            .or_else(|| table.options.first())
            .map(|option| option.value.clone())
            .unwrap_or_default();
    }
    if table.options.is_empty() {
        table.default_value.clear();
    }
    table
}

/// 把用户选择的思考强度写入请求体；空白、未知或该供应商不支持的档位不注入。
pub fn apply_reasoning(
    protocol: ProviderProtocol,
    provider: ReasoningProvider,
    body: &mut Value,
    effort: Option<&str>,
) {
    let Some(raw) = effort.map(str::trim).filter(|value| !value.is_empty()) else {
        return;
    };
    let raw = raw.to_ascii_lowercase();
    let table = provider.table_for(protocol);
    let canonical = match raw.as_str() {
        value if table.contains(value) => value,
        "minimal" => "low",
        "medium" | "xhigh" => "high",
        "ultra" => "max",
        other => other,
    };
    if !table.contains(canonical) {
        return;
    }
    match provider {
        ReasoningProvider::DeepSeek => match protocol {
            ProviderProtocol::OpenAi => {
                if canonical == "none" {
                    body["thinking"] = json!({"type": "disabled"});
                    body["reasoning_effort"] = json!("none");
                } else {
                    body["thinking"] = json!({"type": "enabled"});
                    body["reasoning_effort"] = json!(canonical);
                }
            }
            ProviderProtocol::Anthropic => {
                if canonical == "none" {
                    body["thinking"] = json!({"type": "disabled"});
                    body["output_config"] = json!({"effort": "none"});
                } else {
                    body["thinking"] = json!({"type": "enabled"});
                    body["output_config"] = json!({"effort": canonical});
                }
            }
            ProviderProtocol::Gemini => {}
        },
        ReasoningProvider::OpenAi => {
            body["reasoning_effort"] = json!(canonical);
        }
        ReasoningProvider::Anthropic => {
            body["output_config"] = json!({"effort": canonical});
        }
        ReasoningProvider::Gemini => {
            if !body.get("generationConfig").is_some_and(Value::is_object) {
                body["generationConfig"] = json!({});
            }
            body["generationConfig"]["thinkingConfig"] = json!({"thinkingLevel": canonical});
        }
        ReasoningProvider::Generic => {}
    }
}

/// 使用自定义模型能力配置写入思考字段：
/// - `supportsReasoning !== true` 时不注入任何思考字段（对齐 `!r.supportsReasoning` 删除 reasoning）；
/// - 显式 `none` 且允许关闭思考时走旧逻辑（DeepSeek 写 `thinking.type = disabled`）；
/// - `onlyReasoning` / `canDisableThinking === false` 强制思考：未选档位时取
///   `defaultEffort`/`effort`，再按 `supportedEfforts` clamp，最后兜底 `high`；
/// - 配置了 `supportedEfforts` 时即使未识别的端点也按协议写入对应思考字段。
pub fn apply_reasoning_for_model(
    protocol: ProviderProtocol,
    provider: ReasoningProvider,
    model: Option<&CustomModel>,
    body: &mut Value,
    effort: Option<&str>,
) {
    let Some(model) = model else {
        apply_reasoning(protocol, provider, body, effort);
        return;
    };
    if model.supports_reasoning != Some(true) {
        return;
    }
    let requested = effort.map(str::trim).filter(|value| !value.is_empty());
    let is_none = requested
        .map(|value| value.eq_ignore_ascii_case("none"))
        .unwrap_or(false);
    if is_none && can_disable_thinking(model) {
        apply_reasoning(protocol, provider, body, Some("none"));
        return;
    }
    let overrides = if is_none {
        ThinkingOverrides::default()
    } else if let Some(requested) = requested {
        ThinkingOverrides {
            is_thinking: Some(true),
            reasoning_effort: Some(requested.to_string()),
        }
    } else {
        ThinkingOverrides::default()
    };
    let settings = resolve_reasoning_settings(model, &overrides);
    if !settings.is_thinking {
        return;
    }
    let explicit_supported = resolve_supported_efforts(model);
    let effort_value = settings.reasoning_effort.unwrap_or_else(|| {
        if explicit_supported.is_some() {
            fallback_reasoning_effort(model)
        } else {
            "high".to_string()
        }
    });
    if explicit_supported.is_some() {
        inject_reasoning_effort(protocol, provider, body, &effort_value);
    } else {
        apply_reasoning(protocol, provider, body, Some(&effort_value));
    }
}

fn inject_reasoning_effort(
    protocol: ProviderProtocol,
    provider: ReasoningProvider,
    body: &mut Value,
    effort: &str,
) {
    match provider {
        ReasoningProvider::DeepSeek => match protocol {
            ProviderProtocol::OpenAi => {
                body["thinking"] = json!({"type": "enabled"});
                body["reasoning_effort"] = json!(effort);
            }
            ProviderProtocol::Anthropic => {
                body["thinking"] = json!({"type": "enabled"});
                body["output_config"] = json!({"effort": effort});
            }
            ProviderProtocol::Gemini => {}
        },
        ReasoningProvider::Gemini => {
            if !body.get("generationConfig").is_some_and(Value::is_object) {
                body["generationConfig"] = json!({});
            }
            body["generationConfig"]["thinkingConfig"] = json!({"thinkingLevel": effort});
        }
        _ => match protocol {
            ProviderProtocol::OpenAi => {
                body["reasoning_effort"] = json!(effort);
            }
            ProviderProtocol::Anthropic => {
                body["output_config"] = json!({"effort": effort});
            }
            ProviderProtocol::Gemini => {
                if !body.get("generationConfig").is_some_and(Value::is_object) {
                    body["generationConfig"] = json!({});
                }
                body["generationConfig"]["thinkingConfig"] = json!({"thinkingLevel": effort});
            }
        },
    }
}

/// Responses API 的思考强度字段是顶层 `reasoning: { effort }`（与 Chat 的
/// `reasoning_effort` / `thinking` 不同）。解析规则与 [`apply_reasoning_for_model`] 一致：
/// - 配置了模型：`supportsReasoning` 才注入；显式 `none` 且允许关闭思考时写 `none`；
///   强制思考或指定档位按 `supportedEfforts` clamp，未指定时用默认档位/兜底；
/// - 未配置模型：仅 OpenAI 目录模型按供应商档位表写入（保留 `medium` 等原值）。
pub fn apply_reasoning_for_responses(
    provider: ReasoningProvider,
    model: Option<&CustomModel>,
    body: &mut Value,
    effort: Option<&str>,
) {
    let Some(model) = model else {
        if provider != ReasoningProvider::OpenAi {
            return;
        }
        let table = provider.table_for(ProviderProtocol::OpenAi);
        let Some(raw) = effort.map(str::trim).filter(|value| !value.is_empty()) else {
            return;
        };
        let raw = raw.to_ascii_lowercase();
        let value = if table.contains(&raw) {
            raw
        } else {
            match raw.as_str() {
                "xhigh" | "max" | "ultra" => "high".to_string(),
                _ => return,
            }
        };
        if table.contains(&value) {
            body["reasoning"] = json!({ "effort": value });
        }
        return;
    };
    if model.supports_reasoning != Some(true) {
        return;
    }
    let requested = effort.map(str::trim).filter(|value| !value.is_empty());
    let is_none = requested
        .map(|value| value.eq_ignore_ascii_case("none"))
        .unwrap_or(false);
    let effort_value = if is_none && can_disable_thinking(model) {
        Some("none".to_string())
    } else {
        let overrides = if is_none {
            ThinkingOverrides::default()
        } else if let Some(requested) = requested {
            ThinkingOverrides {
                is_thinking: Some(true),
                reasoning_effort: Some(requested.to_string()),
            }
        } else {
            ThinkingOverrides::default()
        };
        let settings = resolve_reasoning_settings(model, &overrides);
        if !settings.is_thinking {
            None
        } else {
            Some(settings.reasoning_effort.unwrap_or_else(|| {
                if resolve_supported_efforts(model).is_some() {
                    fallback_reasoning_effort(model)
                } else {
                    "high".to_string()
                }
            }))
        }
    };
    if let Some(value) = effort_value.filter(|value| !value.is_empty()) {
        body["reasoning"] = json!({ "effort": value });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn deepseek_table_has_documented_levels_and_defaults_to_high() {
        let table = table_for("openai", "https://api.deepseek.com", "deepseek-flash");
        assert_eq!(table.provider, "deepseek");
        assert_eq!(table.default_value, "high");
        let values: Vec<&str> = table.options.iter().map(|o| o.value.as_str()).collect();
        assert_eq!(values, vec!["none", "low", "high", "max"]);
        // 仅凭模型名也能识别 DeepSeek。
        let by_model = table_for(
            "anthropic",
            "https://gateway.example.com",
            "deepseek-v4-pro",
        );
        assert_eq!(by_model.provider, "deepseek");
        assert_eq!(by_model.options.len(), 4);
    }

    #[test]
    fn deepseek_openai_body_sets_thinking_and_reasoning_effort() {
        let mut body = json!({"model": "deepseek-flash", "messages": []});
        apply_reasoning(
            ProviderProtocol::OpenAi,
            ReasoningProvider::DeepSeek,
            &mut body,
            Some("max"),
        );
        assert_eq!(body["thinking"]["type"], "enabled");
        assert_eq!(body["reasoning_effort"], "max");

        apply_reasoning(
            ProviderProtocol::OpenAi,
            ReasoningProvider::DeepSeek,
            &mut body,
            Some("none"),
        );
        assert_eq!(body["thinking"]["type"], "disabled");
        assert_eq!(body["reasoning_effort"], "none");

        // 兼容别名与未知值：medium 映射 high，未知值不注入。
        let mut alias_body = json!({"model": "deepseek-flash"});
        apply_reasoning(
            ProviderProtocol::OpenAi,
            ReasoningProvider::DeepSeek,
            &mut alias_body,
            Some("medium"),
        );
        assert_eq!(alias_body["reasoning_effort"], "high");
        let mut unknown_body = json!({"model": "deepseek-flash"});
        apply_reasoning(
            ProviderProtocol::OpenAi,
            ReasoningProvider::DeepSeek,
            &mut unknown_body,
            Some("bogus"),
        );
        assert!(unknown_body.get("reasoning_effort").is_none());
        assert!(unknown_body.get("thinking").is_none());
    }

    #[test]
    fn deepseek_anthropic_and_other_providers_map_to_their_fields() {
        let mut body = json!({"model": "deepseek-flash"});
        apply_reasoning(
            ProviderProtocol::Anthropic,
            ReasoningProvider::DeepSeek,
            &mut body,
            Some("low"),
        );
        assert_eq!(body["thinking"]["type"], "enabled");
        assert_eq!(body["output_config"]["effort"], "low");

        let table = table_for("openai", "https://api.openai.com", "gpt-5");
        assert_eq!(table.provider, "openai");
        assert!(table.options.iter().any(|o| o.value == "medium"));
        let mut openai_body = json!({});
        apply_reasoning(
            ProviderProtocol::OpenAi,
            ReasoningProvider::OpenAi,
            &mut openai_body,
            Some("high"),
        );
        assert_eq!(openai_body["reasoning_effort"], "high");

        let mut gemini_body = json!({"contents": []});
        apply_reasoning(
            ProviderProtocol::Gemini,
            ReasoningProvider::Gemini,
            &mut gemini_body,
            Some("low"),
        );
        assert_eq!(
            gemini_body["generationConfig"]["thinkingConfig"]["thinkingLevel"],
            "low"
        );

        // 未知自定义端点不提供档位，也不注入任何字段。
        let custom = table_for("openai", "https://gateway.example.com", "custom-model");
        assert_eq!(custom.provider, "generic");
        assert!(custom.options.is_empty());
        let mut custom_body = json!({});
        apply_reasoning(
            ProviderProtocol::OpenAi,
            ReasoningProvider::Generic,
            &mut custom_body,
            Some("high"),
        );
        assert!(custom_body.get("reasoning_effort").is_none());
    }

    #[test]
    fn apply_reasoning_for_responses_writes_reasoning_effort_object() {
        // OpenAI 目录模型：使用顶层 reasoning.effort 保留 medium 等原值。
        let mut body = json!({"model": "gpt-5", "input": []});
        apply_reasoning_for_responses(ReasoningProvider::OpenAi, None, &mut body, Some("medium"));
        assert_eq!(body["reasoning"]["effort"], "medium");
        assert!(body.get("reasoning_effort").is_none());

        let mut body = json!({"model": "gpt-5", "input": []});
        apply_reasoning_for_responses(ReasoningProvider::OpenAi, None, &mut body, Some("max"));
        assert_eq!(body["reasoning"]["effort"], "high");

        // 自定义模型：按 supportedEfforts clamp；显式 none 写入关闭思考档位。
        let model = custom_model(json!({
            "id": "m",
            "supportsReasoning": true,
            "reasoning": {"supportedEfforts": ["low", "high"]}
        }));
        let mut body = json!({});
        apply_reasoning_for_responses(
            ReasoningProvider::OpenAi,
            Some(&model),
            &mut body,
            Some("medium"),
        );
        assert_eq!(body["reasoning"]["effort"], "low");
        let mut body = json!({});
        apply_reasoning_for_responses(
            ReasoningProvider::OpenAi,
            Some(&model),
            &mut body,
            Some("none"),
        );
        assert_eq!(body["reasoning"]["effort"], "none");

        // 强制思考：none 也按默认/兜底档位开启。
        let forced = custom_model(json!({
            "id": "m",
            "supportsReasoning": true,
            "onlyReasoning": true,
            "reasoning": {"supportedEfforts": ["low", "high"]}
        }));
        let mut body = json!({});
        apply_reasoning_for_responses(
            ReasoningProvider::OpenAi,
            Some(&forced),
            &mut body,
            Some("none"),
        );
        assert_eq!(body["reasoning"]["effort"], "high");

        // 不支持推理 / 非 OpenAI 未配置模型：不注入。
        let disabled = custom_model(json!({"id": "m", "supportsReasoning": false}));
        let mut body = json!({});
        apply_reasoning_for_responses(
            ReasoningProvider::OpenAi,
            Some(&disabled),
            &mut body,
            Some("high"),
        );
        assert!(body.get("reasoning").is_none());
        let mut body = json!({});
        apply_reasoning_for_responses(ReasoningProvider::Generic, None, &mut body, Some("high"));
        assert!(body.get("reasoning").is_none());
    }

    fn custom_model(value: Value) -> CustomModel {
        agent_models::normalize_local_custom_model(&value).unwrap()
    }

    #[test]
    fn table_for_model_prefers_custom_supported_efforts_and_respects_supports_reasoning() {
        let configured = custom_model(json!({
            "id": "my-model",
            "supportsReasoning": true,
            "reasoning": {
                "defaultEffort": "high",
                "supportedEfforts": ["low", "high", "max"]
            }
        }));
        let table = table_for_model(
            "openai",
            "https://gateway.example.com",
            "my-model",
            Some(&configured),
        );
        assert_eq!(table.provider, "generic");
        assert_eq!(table.default_value, "high");
        let values: Vec<&str> = table.options.iter().map(|o| o.value.as_str()).collect();
        assert_eq!(values, vec!["low", "high", "max"]);

        let disabled = custom_model(json!({"id": "m", "supportsReasoning": false}));
        let table = table_for_model("openai", "https://api.deepseek.com", "m", Some(&disabled));
        assert!(table.options.is_empty());
        assert!(table.default_value.is_empty());

        // 未配置 supportedEfforts 时退回供应商目录表，并按 onlyReasoning 去掉 none。
        let forced = custom_model(json!({
            "id": "m",
            "supportsReasoning": true,
            "onlyReasoning": true,
            "reasoning": {"defaultEffort": "xhigh"}
        }));
        let table = table_for_model(
            "openai",
            "https://api.deepseek.com",
            "deepseek-flash",
            Some(&forced),
        );
        let values: Vec<&str> = table.options.iter().map(|o| o.value.as_str()).collect();
        assert_eq!(values, vec!["low", "high", "max"]);
        assert_eq!(table.default_value, "high");
    }

    #[test]
    fn table_for_model_keeps_explicit_none_only_when_thinking_can_be_disabled() {
        let toggle = custom_model(json!({
            "id": "m",
            "supportsReasoning": true,
            "reasoning": {
                "defaultEffort": "low",
                "supportedEfforts": ["none", "low", "high", "max"],
                "canDisableThinking": true
            }
        }));
        let table = table_for_model(
            "openai",
            "https://gateway.example.com/v1",
            "m",
            Some(&toggle),
        );
        let values: Vec<&str> = table.options.iter().map(|o| o.value.as_str()).collect();
        assert_eq!(values, vec!["none", "low", "high", "max"]);
        assert_eq!(table.default_value, "low");

        // onlyReasoning 强制思考：过滤 none，默认档位回退到有效档位。
        let forced = custom_model(json!({
            "id": "m",
            "supportsReasoning": true,
            "onlyReasoning": true,
            "reasoning": {
                "defaultEffort": "none",
                "supportedEfforts": ["none", "low", "high"]
            }
        }));
        let table = table_for_model(
            "openai",
            "https://gateway.example.com/v1",
            "m",
            Some(&forced),
        );
        let values: Vec<&str> = table.options.iter().map(|o| o.value.as_str()).collect();
        assert_eq!(values, vec!["low", "high"]);
        assert_eq!(table.default_value, "low");

        // 仅配置 none 且不可关闭思考：不提供档位。
        let none_only = custom_model(json!({
            "id": "m",
            "supportsReasoning": true,
            "onlyReasoning": true,
            "reasoning": {"supportedEfforts": ["none"]}
        }));
        let table = table_for_model(
            "openai",
            "https://gateway.example.com/v1",
            "m",
            Some(&none_only),
        );
        assert!(table.options.is_empty());
        assert!(table.default_value.is_empty());
    }

    #[test]
    fn apply_reasoning_for_model_enforces_capabilities_and_effort_clamping() {
        // supportsReasoning=false：不注入任何思考字段。
        let disabled = custom_model(json!({"id": "m", "supportsReasoning": false}));
        let mut body = json!({"model": "m"});
        apply_reasoning_for_model(
            ProviderProtocol::OpenAi,
            ReasoningProvider::DeepSeek,
            Some(&disabled),
            &mut body,
            Some("max"),
        );
        assert!(body.get("reasoning_effort").is_none());
        assert!(body.get("thinking").is_none());

        // 显式 supportedEfforts：medium 按原始规则向下 clamp 到 low，未知端点也按协议注入。
        let configured = custom_model(json!({
            "id": "m",
            "supportsReasoning": true,
            "reasoning": {
                "defaultEffort": "high",
                "supportedEfforts": ["low", "high", "max"]
            }
        }));
        let mut body = json!({"model": "m"});
        apply_reasoning_for_model(
            ProviderProtocol::OpenAi,
            ReasoningProvider::Generic,
            Some(&configured),
            &mut body,
            Some("medium"),
        );
        assert_eq!(body["reasoning_effort"], "low");

        // 强制思考：选 none 也按 defaultEffort/effort 开启思考。
        let forced = custom_model(json!({
            "id": "deepseek-flash",
            "supportsReasoning": true,
            "onlyReasoning": true,
            "reasoning": {
                "defaultEffort": "high",
                "supportedEfforts": ["low", "high"]
            }
        }));
        let mut body = json!({"model": "deepseek-flash"});
        apply_reasoning_for_model(
            ProviderProtocol::OpenAi,
            ReasoningProvider::DeepSeek,
            Some(&forced),
            &mut body,
            Some("none"),
        );
        assert_eq!(body["thinking"]["type"], "enabled");
        assert_eq!(body["reasoning_effort"], "high");

        // 允许关闭思考的模型选 none：沿用 DeepSeek 关闭思考的字段。
        let optional = custom_model(json!({
            "id": "deepseek-flash",
            "supportsReasoning": true,
            "reasoning": {
                "defaultEffort": "high",
                "supportedEfforts": ["low", "high"],
                "canDisableThinking": true
            }
        }));
        let mut body = json!({"model": "deepseek-flash"});
        apply_reasoning_for_model(
            ProviderProtocol::OpenAi,
            ReasoningProvider::DeepSeek,
            Some(&optional),
            &mut body,
            Some("none"),
        );
        assert_eq!(body["thinking"]["type"], "disabled");
        assert_eq!(body["reasoning_effort"], "none");

        // 非强制且未选择档位时不注入思考字段。
        let mut body = json!({"model": "m"});
        apply_reasoning_for_model(
            ProviderProtocol::OpenAi,
            ReasoningProvider::DeepSeek,
            Some(&optional),
            &mut body,
            None,
        );
        assert!(body.get("reasoning_effort").is_none());
        assert!(body.get("thinking").is_none());

        // 未配置 supportedEfforts 时沿用供应商表与别名（DeepSeek medium → high）。
        let catalog_only = custom_model(json!({
            "id": "deepseek-flash",
            "supportsReasoning": true,
            "reasoning": {"defaultEffort": "high"}
        }));
        let mut body = json!({"model": "deepseek-flash"});
        apply_reasoning_for_model(
            ProviderProtocol::OpenAi,
            ReasoningProvider::DeepSeek,
            Some(&catalog_only),
            &mut body,
            Some("medium"),
        );
        assert_eq!(body["thinking"]["type"], "enabled");
        assert_eq!(body["reasoning_effort"], "high");
    }
}
