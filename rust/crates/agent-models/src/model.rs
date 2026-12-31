//! 自定义模型字段与规范化。
//!
//! 对齐原始 `normalizeLocalCustomModel`：只保留白名单字段，字符串 trim 后为空则省略，
//! 数值/布尔字段只在类型匹配时保留，`reasoning` 仅接受对象原样保留，
//! `contextWindow` 仅保留正整数 `supportedLengths` 且 `defaultLength` 必须属于候选。

use serde::{Deserialize, Serialize};
use serde_json::Value;

/// 自定义模型配置错误。
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ModelConfigError {
    /// 模型对象不合法（缺少 id、不是对象等）。
    #[error("{0}")]
    InvalidModel(String),
    /// 存储或读取 `models.json` 失败。
    #[error("{0}")]
    Io(String),
    /// `models.json` 顶层不是对象或 JSON 解析失败。
    #[error("Invalid models.json format")]
    InvalidFileFormat,
}

/// 上下文长度档位配置（`contextWindow: { supportedLengths, defaultLength }`）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ModelContextWindow {
    #[serde(default)]
    pub supported_lengths: Vec<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default_length: Option<i64>,
}

/// Ignore obsolete options when loading a previously saved model.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct CompactionSettings {
    pub post_turn_compact_threshold_percent: u8,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub auto_compact_threshold_percent: Option<u8>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub auto_compact_token_limit: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub compact_prompt: Option<String>,
}

impl CompactionSettings {
    /// 比例跟随当前上下文档位变化。未配置时由运行时应用默认的 90% 上限。
    pub fn token_limit(&self, window: Option<i64>) -> Option<i64> {
        self.auto_compact_token_limit.or_else(|| {
            let percent = self.auto_compact_threshold_percent?;
            let tokens = i128::from(window.filter(|w| *w > 0)?) * i128::from(percent) / 100;
            Some((tokens as i64).max(1))
        })
    }

    pub fn validate(&self) -> Result<(), ModelConfigError> {
        if self.post_turn_compact_threshold_percent > 100
            || self
                .auto_compact_threshold_percent
                .is_some_and(|p| !(1..=90).contains(&p))
            || self.auto_compact_token_limit.is_some_and(|n| n <= 0)
            || (self.auto_compact_threshold_percent.is_some()
                && self.auto_compact_token_limit.is_some())
        {
            return Err(ModelConfigError::InvalidModel(
                "压缩阈值不在有效范围内".into(),
            ));
        }
        Ok(())
    }
}

/// 自定义模型条目。
///
/// 字段顺序与原始规范化输出一致；未设置的字段序列化时省略，保证写回 `models.json`
/// 的形状与原始实现一致。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct CustomModel {
    pub id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub vendor: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub api_key: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_input_tokens: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_output_tokens: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub temperature: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub supports_tool_call: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub supports_images: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub supports_audio: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub compaction: Option<CompactionSettings>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub supports_reasoning: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub only_reasoning: Option<bool>,
    /// 推理配置对象；原始实现原样保留（effort / defaultEffort / supportedEfforts /
    /// canDisableThinking / summary 等，未知键也保留）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reasoning: Option<Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub context_window: Option<ModelContextWindow>,
}

impl CustomModel {
    /// 推理对象里的字符串字段；非字符串或缺失返回 `None`。
    pub fn reasoning_str(&self, key: &str) -> Option<&str> {
        self.reasoning.as_ref()?.get(key)?.as_str()
    }

    /// 推理对象里的布尔字段；非布尔或缺失返回 `None`。
    pub fn reasoning_bool(&self, key: &str) -> Option<bool> {
        self.reasoning.as_ref()?.get(key)?.as_bool()
    }

    /// `reasoning.supportedEfforts` 原始数组（不做合法性过滤）。
    pub fn reasoning_supported_efforts_raw(&self) -> Vec<String> {
        self.reasoning
            .as_ref()
            .and_then(|value| value.get("supportedEfforts"))
            .and_then(Value::as_array)
            .map(|items| {
                items
                    .iter()
                    .filter_map(Value::as_str)
                    .map(str::to_string)
                    .collect()
            })
            .unwrap_or_default()
    }
}

fn number_as_i64(value: &Value) -> Option<i64> {
    let number = value.as_number()?;
    number.as_i64().or_else(|| {
        number
            .as_f64()
            .filter(|value| value.is_finite() && value.fract() == 0.0)
            .map(|value| value as i64)
    })
}

fn trimmed_nonempty(object: &serde_json::Map<String, Value>, key: &str) -> Option<String> {
    let raw = object.get(key)?.as_str()?;
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed.to_string())
    }
}

fn number_field(object: &serde_json::Map<String, Value>, key: &str) -> Option<i64> {
    object.get(key).and_then(number_as_i64)
}

fn bool_field(object: &serde_json::Map<String, Value>, key: &str) -> Option<bool> {
    object.get(key)?.as_bool()
}

/// 按原始规范化规则，把任意 JSON 对象转换为 [`CustomModel`]。
pub fn normalize_local_custom_model(value: &Value) -> Result<CustomModel, ModelConfigError> {
    let object = value
        .as_object()
        .ok_or_else(|| ModelConfigError::InvalidModel("model must be an object".to_string()))?;
    let id = object
        .get("id")
        .and_then(Value::as_str)
        .ok_or_else(|| ModelConfigError::InvalidModel("Model id is required".to_string()))?
        .trim()
        .to_string();

    let reasoning = match object.get("reasoning") {
        Some(Value::Object(_)) => object.get("reasoning").cloned(),
        _ => None,
    };

    let mut context_window = None;
    if let Some(window) = object.get("contextWindow").and_then(Value::as_object) {
        let mut supported_lengths: Vec<i64> = window
            .get("supportedLengths")
            .and_then(Value::as_array)
            .map(|items| {
                items
                    .iter()
                    .filter_map(number_as_i64)
                    .filter(|length| *length > 0)
                    .collect()
            })
            .unwrap_or_default();
        if !supported_lengths.is_empty() {
            let mut default_length = None;
            if let Some(default) = window.get("defaultLength").and_then(number_as_i64) {
                if supported_lengths.contains(&default) {
                    default_length = Some(default);
                }
            }
            // 原始实现不做去重，仅过滤正整数并保留顺序。
            supported_lengths.shrink_to_fit();
            context_window = Some(ModelContextWindow {
                supported_lengths,
                default_length,
            });
        }
    }

    let mut compaction: Option<CompactionSettings> = object
        .get("compaction")
        .filter(|value| !value.is_null())
        .map(|value| serde_json::from_value(value.clone()))
        .transpose()
        .map_err(|_| ModelConfigError::InvalidModel("压缩配置格式错误".into()))?;
    if let Some(settings) = &mut compaction {
        settings.validate()?;
        settings.compact_prompt = settings
            .compact_prompt
            .take()
            .filter(|s| !s.trim().is_empty());
    }
    Ok(CustomModel {
        id,
        name: trimmed_nonempty(object, "name"),
        vendor: trimmed_nonempty(object, "vendor"),
        url: trimmed_nonempty(object, "url"),
        api_key: trimmed_nonempty(object, "apiKey"),
        max_input_tokens: number_field(object, "maxInputTokens"),
        max_output_tokens: number_field(object, "maxOutputTokens"),
        temperature: object.get("temperature").and_then(Value::as_f64),
        supports_tool_call: bool_field(object, "supportsToolCall"),
        supports_images: bool_field(object, "supportsImages"),
        supports_audio: bool_field(object, "supportsAudio"),
        compaction,
        supports_reasoning: bool_field(object, "supportsReasoning"),
        only_reasoning: bool_field(object, "onlyReasoning"),
        reasoning,
        context_window,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn normalizes_whitelist_fields_and_trims_strings() {
        let model = normalize_local_custom_model(&json!({
            "id": "  my-model  ",
            "name": "  My Model ",
            "vendor": " ",
            "url": " https://gateway.example.com/v1 ",
            "apiKey": " sk-1 ",
            "maxInputTokens": 128000,
            "maxOutputTokens": 8192,
            "temperature": 0.6,
            "supportsToolCall": true,
            "supportsImages": false,
            "supportsReasoning": true,
            "onlyReasoning": false,
            "reasoning": {"defaultEffort": "high", "supportedEfforts": ["low", "high"], "custom": 1},
            "contextWindow": {"supportedLengths": [32000, 0, -1, 128000, 128000], "defaultLength": 128000},
            "unknown": "dropped"
        }))
        .unwrap();
        assert_eq!(model.id, "my-model");
        assert_eq!(model.name.as_deref(), Some("My Model"));
        assert_eq!(model.vendor, None);
        assert_eq!(model.url.as_deref(), Some("https://gateway.example.com/v1"));
        assert_eq!(model.api_key.as_deref(), Some("sk-1"));
        assert_eq!(model.max_input_tokens, Some(128000));
        assert_eq!(model.max_output_tokens, Some(8192));
        assert_eq!(model.temperature, Some(0.6));
        assert_eq!(model.supports_tool_call, Some(true));
        assert_eq!(model.supports_images, Some(false));
        assert_eq!(model.supports_reasoning, Some(true));
        assert_eq!(model.only_reasoning, Some(false));
        assert_eq!(model.reasoning.as_ref().unwrap()["custom"], 1);
        let window = model.context_window.as_ref().unwrap();
        assert_eq!(window.supported_lengths, vec![32000, 128000, 128000]);
        assert_eq!(window.default_length, Some(128000));
        let serialized = serde_json::to_value(&model).unwrap();
        assert!(serialized.get("unknown").is_none());
        assert!(serialized.get("vendor").is_none());
        assert_eq!(serialized["apiKey"], "sk-1");
    }

    #[test]
    fn drops_wrong_types_and_default_length_must_be_in_lengths() {
        let model = normalize_local_custom_model(&json!({
            "id": "m",
            "maxInputTokens": "100",
            "maxOutputTokens": true,
            "temperature": "0.5",
            "supportsToolCall": "yes",
            "reasoning": ["low"],
            "contextWindow": {"supportedLengths": [1000, 2000], "defaultLength": 3000}
        }))
        .unwrap();
        assert_eq!(model.max_input_tokens, None);
        assert_eq!(model.max_output_tokens, None);
        assert_eq!(model.temperature, None);
        assert_eq!(model.supports_tool_call, None);
        assert_eq!(model.reasoning, None);
        assert_eq!(model.context_window.unwrap().default_length, None);
    }

    #[test]
    fn context_window_is_dropped_when_no_valid_lengths() {
        let model = normalize_local_custom_model(&json!({
            "id": "m",
            "contextWindow": {"supportedLengths": [0, -5], "defaultLength": 0}
        }))
        .unwrap();
        assert!(model.context_window.is_none());
    }

    #[test]
    fn compaction_settings_follow_window_changes_and_validate_units() {
        let parse = |settings: Value| {
            normalize_local_custom_model(&json!({"id":"chat", "compaction":settings}))
                .map(|model| model.compaction.unwrap())
        };
        let pct = parse(json!({"autoCompactThresholdPercent": 75, "compactPrompt":"  "})).unwrap();
        assert_eq!(pct.token_limit(Some(100_000)), Some(75_000));
        assert_eq!(pct.token_limit(Some(32_000)), Some(24_000));
        assert_eq!(pct.token_limit(None), None);
        assert!(pct.compact_prompt.is_none());
        let fixed = parse(json!({"autoCompactTokenLimit": 4500})).unwrap();
        assert_eq!(fixed.token_limit(None), Some(4500));
        assert_eq!(fixed.token_limit(Some(64_000)), Some(4500));
        for invalid in [
            json!({"autoCompactThresholdPercent": 0}),
            json!({"autoCompactThresholdPercent": 91}),
            json!({"autoCompactTokenLimit": 0}),
            json!({"autoCompactTokenLimit": 42, "autoCompactThresholdPercent": 75}),
            json!({"postTurnCompactThresholdPercent": 101}),
        ] {
            assert!(parse(invalid).is_err());
        }
    }

    #[test]
    fn rejects_non_string_id() {
        assert!(normalize_local_custom_model(&json!({"id": 1})).is_err());
        assert!(normalize_local_custom_model(&json!([])).is_err());
    }
}
