//! 模型能力控制规则：对齐原始 CodeBuddy 扩展与 harness 运行时实现。
//!
//! 包括：
//! - 推理开关/档位：`VALID_REASONING_EFFORTS`、`normalizeReasoningEffort`、
//!   `resolveSupportedEfforts`、`clampEffortToSupported`、`isThinkingForced`、
//!   `canToggleThinking`、`resolveModelSettings`（扩展 372014 / 942683 / 664442）；
//! - 上下文长度：`resolveModelContextWindow` / `resolveEffectiveContextTokens`（147745）、
//!   `normalizeSupportedContextWindows` / `resolveEffectiveContextBudget`（5737 / 71058）；
//! - 输出长度：`validateMaxTokens` / `getMaxOutputTokens`（5737，上限 100000、
//!   环境变量 `CODEBUDDY_CODE_MAX_OUTPUT_TOKENS` 覆盖）；
//! - 温度：模型配置有值用模型值，自定义模型缺省省略，非自定义默认 1；
//! - 图片 / 工具调用：`getImageInputMode`、`supportsToolCall === false` 时从请求体剥离
//!   `tools` / `tool_choice`，`supportsImages === false` 时把数组 content 扁平为文本。

use crate::model::{CustomModel, ModelContextWindow};
use serde_json::{Value, json};

/// 合法推理档位（顺序即强弱顺序，与原始 `VALID_REASONING_EFFORTS` 一致）。
pub const VALID_REASONING_EFFORTS: [&str; 6] = ["minimal", "low", "medium", "high", "xhigh", "max"];

/// 输出 token 上限（原始 `validateMaxTokens` 上限 100000）。
pub const MAX_OUTPUT_TOKENS_LIMIT: i64 = 100_000;

/// 环境变量覆盖最大输出 token（原始 `CODEBUDDY_CODE_MAX_OUTPUT_TOKENS`）。
pub const ENV_CODEBUDDY_CODE_MAX_OUTPUT_TOKENS: &str = "CODEBUDDY_CODE_MAX_OUTPUT_TOKENS";

/// 非自定义模型缺省温度（原始 `DEFAULT_TEMPERATURE = 1`）。
pub const DEFAULT_TEMPERATURE: f64 = 1.0;

/// 上下文长度档位最少可选数量（原始 `MIN_SELECTABLE_CONTEXT_LENGTHS = 2`）。
const MIN_SELECTABLE_CONTEXT_LENGTHS: usize = 2;

/// 原始 `normalizeReasoningEffort`：仅接受合法档位字符串，大小写敏感。
pub fn normalize_reasoning_effort(value: &str) -> Option<&'static str> {
    VALID_REASONING_EFFORTS
        .iter()
        .copied()
        .find(|effort| *effort == value)
}

/// 原始 `resolveSupportedEfforts`：过滤掉非法档位；为空时视为未配置。
/// 另外保留模型配置里显式声明的 `none`（关闭思考），使配置页的“全档位含 none”
/// 与 `canDisableThinking` 语义在 Rust 档位表里保持一致。
pub fn resolve_supported_efforts(model: &CustomModel) -> Option<Vec<String>> {
    let efforts: Vec<String> = model
        .reasoning_supported_efforts_raw()
        .into_iter()
        .filter_map(|value| normalize_config_effort(&value))
        .collect();
    if efforts.is_empty() {
        None
    } else {
        Some(efforts)
    }
}

/// 配置层允许的档位：在 `VALID_REASONING_EFFORTS` 之外额外接受 `none`（关闭思考）。
fn normalize_config_effort(value: &str) -> Option<String> {
    if value == "none" {
        return Some(value.to_string());
    }
    normalize_reasoning_effort(value).map(str::to_string)
}

/// 原始 `resolveDefaultEffort`：`defaultEffort` 优先，其次 `effort`，均需合法；
/// 配置层同样接受 `none`。
pub fn resolve_default_effort(model: &CustomModel) -> Option<String> {
    model
        .reasoning_str("defaultEffort")
        .and_then(normalize_config_effort)
        .or_else(|| {
            model
                .reasoning_str("effort")
                .and_then(normalize_config_effort)
        })
}

/// 原始 `clampEffortToSupported`：不在支持列表时优先向下找最近支持档位，
/// 找不到则取支持列表里最弱的档位。
pub fn clamp_effort_to_supported(
    effort: Option<&str>,
    supported: Option<&[String]>,
) -> Option<String> {
    let effort = effort.filter(|value| !value.is_empty())?;
    let Some(supported) = supported.filter(|items| !items.is_empty()) else {
        return Some(effort.to_string());
    };
    if supported.iter().any(|item| item == effort) {
        return Some(effort.to_string());
    }
    let Some(index) = VALID_REASONING_EFFORTS
        .iter()
        .position(|item| *item == effort)
    else {
        return supported.first().cloned();
    };
    for lower in (0..index).rev() {
        let candidate = VALID_REASONING_EFFORTS[lower];
        if supported.iter().any(|item| item == candidate) {
            return Some(candidate.to_string());
        }
    }
    let mut sorted = supported.to_vec();
    sorted.sort_by_key(|item| {
        VALID_REASONING_EFFORTS
            .iter()
            .position(|valid| valid == item)
            .unwrap_or(usize::MAX)
    });
    sorted.into_iter().next()
}

/// 原始 `isThinkingForced`：`onlyReasoning === true` 或 `reasoning.canDisableThinking === false`。
pub fn is_thinking_forced(model: &CustomModel) -> bool {
    model.only_reasoning == Some(true) || model.reasoning_bool("canDisableThinking") == Some(false)
}

/// 原始 `canDisableThinking`：`onlyReasoning` 为真返回 false，否则看 `canDisableThinking !== false`。
pub fn can_disable_thinking(model: &CustomModel) -> bool {
    if model.only_reasoning == Some(true) {
        return false;
    }
    model.reasoning_bool("canDisableThinking") != Some(false)
}

/// 原始 `canToggleThinking`：`!!supportsReasoning && !isThinkingForced`。
pub fn can_toggle_thinking(model: &CustomModel) -> bool {
    model.supports_reasoning == Some(true) && !is_thinking_forced(model)
}

/// 调用方对本次会话的思考覆盖（对应扩展 `resolveModelSettings` 的第二个参数）。
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ThinkingOverrides {
    /// 是否开启思考；`None` 表示未指定。
    pub is_thinking: Option<bool>,
    /// 请求的推理档位；`None` 表示未指定。
    pub reasoning_effort: Option<String>,
}

/// 解析后的思考设置。
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ThinkingSettings {
    pub is_thinking: bool,
    pub reasoning_effort: Option<String>,
}

/// 原始 `resolveModelSettings` 的推理部分：
/// - `isThinking = isThinkingForced || (supportsReasoning && overrides.isThinking === true)`
/// - 开启时：`clamp(normalize(overrides.reasoningEffort)) ?? clamp(resolveDefaultEffort)`。
pub fn resolve_reasoning_settings(
    model: &CustomModel,
    overrides: &ThinkingOverrides,
) -> ThinkingSettings {
    let forced = is_thinking_forced(model);
    let supports = model.supports_reasoning == Some(true);
    let is_thinking = forced || (supports && overrides.is_thinking == Some(true));
    if !is_thinking {
        return ThinkingSettings::default();
    }
    let supported = resolve_supported_efforts(model);
    let requested = overrides
        .reasoning_effort
        .as_deref()
        .and_then(normalize_reasoning_effort);
    let default_effort = resolve_default_effort(model).filter(|value| value != "none");
    let effort = clamp_effort_to_supported(requested, supported.as_deref())
        .or_else(|| clamp_effort_to_supported(default_effort.as_deref(), supported.as_deref()));
    ThinkingSettings {
        is_thinking: true,
        reasoning_effort: effort,
    }
}

/// 原始 `configureThinkingSettings` 的兜底：开启思考但没有档位时 clamp `high`（失败再用 `high`）。
pub fn fallback_reasoning_effort(model: &CustomModel) -> String {
    let supported: Option<Vec<String>> = resolve_supported_efforts(model)
        .map(|items| {
            items
                .into_iter()
                .filter(|value| value != "none")
                .collect::<Vec<_>>()
        })
        .filter(|items| !items.is_empty());
    clamp_effort_to_supported(Some("high"), supported.as_deref())
        .unwrap_or_else(|| "high".to_string())
}

/// 模型运行时设置（对应扩展 `resolveModelSettings` 的返回：思考开关、档位、上下文长度与 token）。
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ModelRuntimeSettings {
    pub is_thinking: bool,
    pub reasoning_effort: Option<String>,
    pub context_length: Option<String>,
    pub context_tokens: Option<i64>,
}

/// 原始 `resolveModelSettings`：组合思考设置与上下文长度选择。
/// - 上下文候选存在时，选中的 `context_length` 必须命中某个 label，否则回退默认档位；
/// - 候选不存在（不足 2 个）时 `context_length` / `context_tokens` 均为空。
pub fn resolve_model_settings(
    model: &CustomModel,
    overrides: &ThinkingOverrides,
    selected_context_length: Option<&str>,
) -> ModelRuntimeSettings {
    let thinking = resolve_reasoning_settings(model, overrides);
    let resolution = resolve_model_context_window(model);
    let (context_length, context_tokens) = if resolution.choices.is_empty() {
        (None, None)
    } else {
        let label = selected_context_length
            .and_then(|wanted| {
                resolution
                    .choices
                    .iter()
                    .find(|choice| choice.label == wanted)
            })
            .map(|choice| choice.label.clone())
            .or_else(|| resolution.default_label.clone());
        let tokens = label
            .as_deref()
            .and_then(|label| resolve_effective_context_tokens(model, Some(label)));
        (label, tokens)
    };
    ModelRuntimeSettings {
        is_thinking: thinking.is_thinking,
        reasoning_effort: thinking.reasoning_effort,
        context_length,
        context_tokens,
    }
}

/// 原始 `applyReasoningSupplement`：对名单内模型补齐 `canDisableThinking: false` 与
/// `defaultEffort: "high"`（仅在缺失时补）。
pub fn apply_reasoning_supplement(model: &mut CustomModel) {
    const SUPPLEMENT_IDS: [&str; 31] = [
        "auto-pro-x",
        "gpt-5",
        "gpt-5-codex",
        "gpt-5-mini",
        "gpt-5-nano",
        "gpt-5-pro",
        "gpt-5.1",
        "gpt-5.1-chat-latest",
        "gpt-5.1-codex",
        "gpt-5.1-codex-max",
        "gpt-5.1-codex-mini",
        "gpt-5.2",
        "gpt-5.2-chat-latest",
        "gpt-5.2-codex",
        "gpt-5.2-pro",
        "gpt-5.3-codex",
        "gpt-5.3-codex-spark",
        "gpt-5.4",
        "gpt-5.4-mini",
        "gpt-5.4-nano",
        "gpt-5.4-pro",
        "gpt-5.5",
        "gpt-5.5-pro",
        "o1",
        "o1-pro",
        "o3",
        "o3-deep-research",
        "o3-mini",
        "o3-pro",
        "o4-mini",
        "o4-mini-deep-research",
    ];
    if !SUPPLEMENT_IDS.contains(&model.id.as_str()) {
        return;
    }
    let mut map = match model.reasoning.take() {
        Some(Value::Object(map)) => map,
        Some(other) => {
            model.reasoning = Some(other);
            return;
        }
        None => serde_json::Map::new(),
    };
    if !map.contains_key("canDisableThinking") {
        map.insert("canDisableThinking".to_string(), json!(false));
    }
    if !map.contains_key("defaultEffort") {
        map.insert("defaultEffort".to_string(), json!("high"));
    }
    model.reasoning = Some(Value::Object(map));
}

/// 图片输入模式（原始 `getImageInputMode` 对自定义/带 url 模型的分支）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ImageInputMode {
    /// 丢弃图片内容。
    Omit,
    /// 直接以图片内容发送。
    Direct,
    /// 转成文本/占位内容。
    Relay,
}

/// 自定义模型：未显式声明 `supportsImages: false` 时按 `direct` 处理，否则 `omit`。
/// 没有模型配置时按 `omit`（与原始 `if (!e || e.disabled) return "omit"` 一致）。
pub fn get_image_input_mode(model: Option<&CustomModel>) -> ImageInputMode {
    match model {
        None => ImageInputMode::Omit,
        Some(model) if model.supports_images == Some(false) => ImageInputMode::Omit,
        Some(_) => ImageInputMode::Direct,
    }
}

/// 是否可作为工具调用型模型（原始候选池过滤 `supportsToolCall !== false`）。
pub fn is_model_tool_capable(model: &CustomModel) -> bool {
    model.supports_tool_call != Some(false)
}

/// 是否应从请求体剥离工具定义：自定义模型请求 && `supportsToolCall === false` &&
/// 未开启跳过检查特性（原始 `stripToolDefinitions`）。
pub fn should_strip_tool_definitions(
    model: &CustomModel,
    is_custom_model_request: bool,
    skip_tool_call_support_check: bool,
) -> bool {
    is_custom_model_request
        && model.supports_tool_call == Some(false)
        && !skip_tool_call_support_check
}

/// 模型配置的温度解析：配置值优先；自定义模型缺省省略；非自定义默认 [`DEFAULT_TEMPERATURE`]。
pub fn resolve_model_temperature(model: &CustomModel, is_custom: bool) -> Option<f64> {
    if let Some(temperature) = model.temperature {
        Some(temperature)
    } else if is_custom {
        None
    } else {
        Some(DEFAULT_TEMPERATURE)
    }
}

/// 输出 token 校验状态（原始 `validateMaxTokens`）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MaxTokensStatus {
    Invalid,
    Capped,
    Valid,
}

/// 输出 token 校验结果。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MaxTokensValidation {
    pub status: MaxTokensStatus,
    pub effective: i64,
    pub message: String,
}

fn js_parse_int_prefix(value: &str) -> Option<i64> {
    let trimmed = value.trim_start();
    let mut chars = trimmed.chars().peekable();
    let negative = match chars.peek() {
        Some('+') => {
            chars.next();
            false
        }
        Some('-') => {
            chars.next();
            true
        }
        _ => false,
    };
    let digits: String = chars.take_while(|ch| ch.is_ascii_digit()).collect();
    if digits.is_empty() {
        return None;
    }
    let parsed: i128 = digits.parse().ok()?;
    let signed = if negative { -parsed } else { parsed };
    Some(signed.clamp(i64::MIN as i128, i64::MAX as i128) as i64)
}

/// 原始 `validateMaxTokens`：`Number.parseInt(value, 10)`；非正数无效，超过 100000 截断。
pub fn validate_max_tokens(value: &str) -> MaxTokensValidation {
    let Some(parsed) = js_parse_int_prefix(value) else {
        return MaxTokensValidation {
            status: MaxTokensStatus::Invalid,
            effective: 0,
            message: format!(
                "Invalid value: \"{value}\" is not a valid number. Please provide a positive integer."
            ),
        };
    };
    if parsed <= 0 {
        return MaxTokensValidation {
            status: MaxTokensStatus::Invalid,
            effective: 0,
            message: format!("Invalid value: {parsed} must be a positive number."),
        };
    }
    if parsed > MAX_OUTPUT_TOKENS_LIMIT {
        return MaxTokensValidation {
            status: MaxTokensStatus::Capped,
            effective: MAX_OUTPUT_TOKENS_LIMIT,
            message: format!(
                "Value {parsed} exceeds maximum allowed ({MAX_OUTPUT_TOKENS_LIMIT}), capped to {MAX_OUTPUT_TOKENS_LIMIT}."
            ),
        };
    }
    MaxTokensValidation {
        status: MaxTokensStatus::Valid,
        effective: parsed,
        message: String::new(),
    }
}

/// 原始 `ModelUtils.getMaxOutputTokens`：
/// - 基础值 = 模型配置值 `model_max`，否则（允许目录回退时）目录值 `catalog_max`；
/// - 环境变量存在且解析有效/被截断时覆盖：有基础值取 `min(env_effective, base)`，
///   无基础值直接用 `env_effective`；环境变量解析无效则忽略并保留基础值。
pub fn get_max_output_tokens(
    model_max: Option<i64>,
    catalog_max: Option<i64>,
    use_catalog_fallback: bool,
    env_value: Option<&str>,
) -> Option<i64> {
    let base = model_max.or(if use_catalog_fallback {
        catalog_max
    } else {
        None
    });
    let Some(env_value) = env_value.filter(|value| !value.is_empty()) else {
        return base;
    };
    let validation = validate_max_tokens(env_value);
    match validation.status {
        MaxTokensStatus::Invalid => base,
        MaxTokensStatus::Capped | MaxTokensStatus::Valid => Some(match base {
            Some(value) => validation.effective.min(value),
            None => validation.effective,
        }),
    }
}

/// 读取当前进程环境变量并解析模型最大输出 token（自定义模型不做目录回退）。
pub fn resolve_max_output_tokens(
    model: Option<&CustomModel>,
    catalog_max: Option<i64>,
    is_custom: bool,
) -> Option<i64> {
    let env_value = std::env::var(ENV_CODEBUDDY_CODE_MAX_OUTPUT_TOKENS).ok();
    get_max_output_tokens(
        model.and_then(|model| model.max_output_tokens),
        catalog_max,
        !is_custom,
        env_value.as_deref(),
    )
}

fn is_positive_safe_integer(value: i64) -> bool {
    value > 0
}

/// 原始 `normalizeSupportedContextWindows`：过滤正整数、不得超过 `maxInputTokens`、
/// 去重并按升序排序。
pub fn normalize_supported_context_windows(
    supported_lengths: Option<&[i64]>,
    max_input_tokens: Option<i64>,
) -> Vec<i64> {
    let mut values: Vec<i64> = supported_lengths
        .unwrap_or(&[])
        .iter()
        .copied()
        .filter(|length| is_positive_safe_integer(*length))
        .filter(|length| match max_input_tokens {
            None => true,
            Some(max_input) => *length <= max_input,
        })
        .collect();
    values.sort_unstable();
    values.dedup();
    values
}

/// 原始 `resolveEffectiveContextBudget`：
/// `overrideContextWindow`（合法且在候选内）→ `contextWindow.defaultLength`（同上）→
/// 候选首项（至少 2 个候选时）→ `maxInputTokens`（正整数时）。
pub fn resolve_effective_context_budget(
    override_context_window: Option<i64>,
    context_window: Option<&ModelContextWindow>,
    max_input_tokens: Option<i64>,
) -> Option<i64> {
    let supported = normalize_supported_context_windows(
        context_window.map(|window| window.supported_lengths.as_slice()),
        max_input_tokens,
    );
    let is_budget = |value: i64| {
        is_positive_safe_integer(value)
            && supported.len() >= MIN_SELECTABLE_CONTEXT_LENGTHS
            && supported.contains(&value)
    };
    if let Some(override_value) = override_context_window.filter(|value| is_budget(*value)) {
        return Some(override_value);
    }
    if let Some(default_value) = context_window
        .and_then(|window| window.default_length)
        .filter(|value| is_budget(*value))
    {
        return Some(default_value);
    }
    if supported.len() >= MIN_SELECTABLE_CONTEXT_LENGTHS {
        return supported.first().copied();
    }
    max_input_tokens.filter(|value| is_positive_safe_integer(*value))
}

/// 按模型配置解析会话上下文预算（原始 `resolveSessionContextBudget` 对模型参数的用法）。
pub fn resolve_session_context_budget(
    override_context_window: Option<i64>,
    model: &CustomModel,
) -> Option<i64> {
    resolve_effective_context_budget(
        override_context_window,
        model.context_window.as_ref(),
        model.max_input_tokens,
    )
}

/// 模型候选上下文长度集合（过滤 > maxInputTokens、正整数、升序去重）。
pub fn resolve_context_window_lengths(model: &CustomModel) -> Vec<i64> {
    normalize_supported_context_windows(
        model
            .context_window
            .as_ref()
            .map(|window| window.supported_lengths.as_slice()),
        model.max_input_tokens,
    )
}

/// 上下文长度档位（label 例如 `32K` / `128K` / `1M`）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContextWindowChoice {
    pub label: String,
    pub tokens: i64,
}

/// 解析结果；候选不足 2 个时为空（与原始 `MIN_SELECTABLE_CONTEXT_LENGTHS = 2` 一致）。
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ContextWindowResolution {
    pub choices: Vec<ContextWindowChoice>,
    pub default_label: Option<String>,
    pub default_tokens: Option<i64>,
}

/// 原始 `formatTokensAsContextLength`：≥1M 用 `M`，≥1K 用 `K`，保留最多两位小数并去掉尾零。
pub fn format_tokens_as_context_length(tokens: i64) -> Option<String> {
    if tokens <= 0 {
        return None;
    }
    if tokens >= 1_000_000 {
        let text = format!("{:.2}", tokens as f64 / 1_000_000.0);
        Some(format!("{}M", trim_trailing_zeros(&text)))
    } else if tokens >= 1_000 {
        let text = format!("{:.2}", tokens as f64 / 1_000.0);
        Some(format!("{}K", trim_trailing_zeros(&text)))
    } else {
        Some(tokens.to_string())
    }
}

fn trim_trailing_zeros(text: &str) -> String {
    if text.contains('.') {
        text.trim_end_matches('0').trim_end_matches('.').to_string()
    } else {
        text.to_string()
    }
}

/// 原始 `resolveModelContextWindow`：过滤正整数、去重、剔除 > maxInputTokens 的档位；
/// 不足 2 个候选时返回空；默认档位取 `defaultLength`（存在时）否则升序首项。
pub fn resolve_model_context_window(model: &CustomModel) -> ContextWindowResolution {
    let Some(window) = model.context_window.as_ref() else {
        return ContextWindowResolution::default();
    };
    if window.supported_lengths.is_empty() {
        return ContextWindowResolution::default();
    }
    let max_input = model.max_input_tokens.filter(|value| *value > 0);
    let mut seen: Vec<i64> = Vec::new();
    let mut choices: Vec<ContextWindowChoice> = Vec::new();
    for length in &window.supported_lengths {
        if *length <= 0 {
            continue;
        }
        if max_input.is_some_and(|max| *length > max) {
            continue;
        }
        if seen.contains(length) {
            continue;
        }
        let Some(label) = format_tokens_as_context_length(*length) else {
            continue;
        };
        seen.push(*length);
        choices.push(ContextWindowChoice {
            label,
            tokens: *length,
        });
    }
    if choices.len() < MIN_SELECTABLE_CONTEXT_LENGTHS {
        return ContextWindowResolution::default();
    }
    choices.sort_by_key(|choice| choice.tokens);
    let default_tokens = window
        .default_length
        .filter(|value| *value > 0)
        .and_then(|default| {
            choices
                .iter()
                .find(|choice| choice.tokens == default)
                .map(|choice| choice.tokens)
        })
        .unwrap_or_else(|| choices[0].tokens);
    let default_label = choices
        .iter()
        .find(|choice| choice.tokens == default_tokens)
        .map(|choice| choice.label.clone());
    ContextWindowResolution {
        choices,
        default_label,
        default_tokens: Some(default_tokens),
    }
}

/// 原始 `resolveEffectiveContextTokens`：按 label 选择档位，找不到则默认档位。
pub fn resolve_effective_context_tokens(
    model: &CustomModel,
    selected_label: Option<&str>,
) -> Option<i64> {
    let resolution = resolve_model_context_window(model);
    if resolution.choices.is_empty() {
        return None;
    }
    selected_label
        .and_then(|label| {
            resolution
                .choices
                .iter()
                .find(|choice| choice.label == label)
                .map(|choice| choice.tokens)
        })
        .or(resolution.default_tokens)
}

/// 原始 `isContextWindowSupported`：候选至少 2 个且包含指定值。
pub fn is_context_window_supported(model: &CustomModel, value: i64) -> bool {
    let supported = resolve_context_window_lengths(model);
    supported.len() >= MIN_SELECTABLE_CONTEXT_LENGTHS && supported.contains(&value)
}

/// 原始 `isContextWindowOverflowRisk`：
/// 预算与输出上限都有效时，`estimatedInput + maxOutput >= budget` 视为溢出风险。
pub fn is_context_window_overflow_risk(
    estimated_input: i64,
    context_budget: Option<i64>,
    max_output_tokens: Option<i64>,
) -> bool {
    let (Some(budget), Some(max_output)) = (context_budget, max_output_tokens) else {
        return false;
    };
    if budget <= 0 || max_output <= 0 {
        return false;
    }
    estimated_input.saturating_add(max_output) >= budget
}

/// 请求体兼容处理结果（对应原始 `prepareChatCompletionsBody` 的返回标记）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ChatBodyCompat {
    pub changed: bool,
    pub images_flattened: bool,
    pub tools_stripped: bool,
}

/// 原始 `prepareChatCompletionsBody`：
/// - 自定义模型 `supportsImages === false` 时，把 `messages[].content` 数组里
///   `type == "text"` 的部分用 `\n` 拼成纯字符串；
/// - `supportsToolCall === false` 时删除请求体的 `tools` 与 `tool_choice`。
pub fn prepare_chat_completions_body(
    body: &mut Value,
    model: &CustomModel,
    is_custom_model_request: bool,
    skip_tool_call_support_check: bool,
) -> ChatBodyCompat {
    let mut result = ChatBodyCompat::default();
    let flatten_images = is_custom_model_request && model.supports_images == Some(false);
    if flatten_images {
        if let Some(messages) = body.get_mut("messages").and_then(Value::as_array_mut) {
            for message in messages {
                let Some(content) = message.get_mut("content") else {
                    continue;
                };
                let Some(parts) = content.as_array() else {
                    continue;
                };
                let joined = parts
                    .iter()
                    .filter(|part| part.get("type").and_then(Value::as_str) == Some("text"))
                    .filter_map(|part| part.get("text").and_then(Value::as_str))
                    .collect::<Vec<_>>()
                    .join("\n");
                *content = json!(joined);
                result.images_flattened = true;
            }
        }
        if result.images_flattened {
            result.changed = true;
        }
    }
    if should_strip_tool_definitions(model, is_custom_model_request, skip_tool_call_support_check) {
        if let Some(object) = body.as_object_mut() {
            if object.get("tools").is_some() || object.get("tool_choice").is_some() {
                object.remove("tools");
                object.remove("tool_choice");
                result.tools_stripped = true;
                result.changed = true;
            }
        }
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::normalize_local_custom_model;

    fn model(value: Value) -> CustomModel {
        normalize_local_custom_model(&value).unwrap()
    }

    #[test]
    fn reasoning_effort_clamping_walks_down_then_falls_back_to_weakest() {
        let supported = vec!["low".to_string(), "high".to_string(), "max".to_string()];
        assert_eq!(
            clamp_effort_to_supported(Some("high"), Some(&supported)).as_deref(),
            Some("high")
        );
        // medium 向下找 low。
        assert_eq!(
            clamp_effort_to_supported(Some("medium"), Some(&supported)).as_deref(),
            Some("low")
        );
        // xhigh 向下找 high。
        let low_high = vec!["low".to_string(), "high".to_string()];
        assert_eq!(
            clamp_effort_to_supported(Some("xhigh"), Some(&low_high)).as_deref(),
            Some("high")
        );
        // max 向下找 medium。
        let low_medium = vec!["medium".to_string(), "low".to_string()];
        assert_eq!(
            clamp_effort_to_supported(Some("max"), Some(&low_medium)).as_deref(),
            Some("medium")
        );
        // 非法档位直接取支持列表首项。
        assert_eq!(
            clamp_effort_to_supported(Some("bogus"), Some(&supported)).as_deref(),
            Some("low")
        );
        // 未配置支持列表时原样返回。
        assert_eq!(
            clamp_effort_to_supported(Some("xhigh"), None).as_deref(),
            Some("xhigh")
        );
        assert_eq!(clamp_effort_to_supported(None, Some(&supported)), None);
    }

    #[test]
    fn supported_efforts_and_default_effort_follow_original_rules() {
        let m = model(json!({
            "id": "m",
            "supportsReasoning": true,
            "reasoning": {
                "defaultEffort": "high",
                "effort": "low",
                "supportedEfforts": ["low", "bogus", "high", "max"]
            }
        }));
        assert_eq!(
            resolve_supported_efforts(&m),
            Some(vec![
                "low".to_string(),
                "high".to_string(),
                "max".to_string()
            ])
        );
        assert_eq!(resolve_default_effort(&m).as_deref(), Some("high"));

        let only_effort = model(json!({"id": "m", "reasoning": {"effort": "medium"}}));
        assert_eq!(
            resolve_default_effort(&only_effort).as_deref(),
            Some("medium")
        );

        let invalid = model(json!({"id": "m", "reasoning": {"defaultEffort": "turbo"}}));
        assert_eq!(resolve_default_effort(&invalid), None);
        assert_eq!(resolve_supported_efforts(&invalid), None);

        // 配置显式声明 none：保留在支持列表与默认档位中，由 canDisableThinking 约束生效时机。
        let with_none = model(json!({
            "id": "m",
            "supportsReasoning": true,
            "reasoning": {
                "defaultEffort": "none",
                "supportedEfforts": ["none", "low", "high", "max"]
            }
        }));
        assert_eq!(
            resolve_supported_efforts(&with_none),
            Some(vec![
                "none".to_string(),
                "low".to_string(),
                "high".to_string(),
                "max".to_string()
            ])
        );
        assert_eq!(resolve_default_effort(&with_none).as_deref(), Some("none"));
        assert_eq!(fallback_reasoning_effort(&with_none), "high");
        // 关闭思考时的默认档位不应把 none 当作“开启思考后的档位”。
        let fallback = resolve_reasoning_settings(
            &model(json!({
                "id": "m",
                "supportsReasoning": true,
                "reasoning": {
                    "defaultEffort": "none",
                    "supportedEfforts": ["none", "low", "high"]
                }
            })),
            &ThinkingOverrides {
                is_thinking: Some(true),
                reasoning_effort: None,
            },
        );
        assert!(fallback.is_thinking);
        assert_ne!(fallback.reasoning_effort.as_deref(), Some("none"));
    }

    #[test]
    fn thinking_forced_and_toggle_follow_original_rules() {
        let only = model(json!({"id": "m", "supportsReasoning": true, "onlyReasoning": true}));
        assert!(is_thinking_forced(&only));
        assert!(!can_disable_thinking(&only));
        assert!(!can_toggle_thinking(&only));

        let no_disable = model(json!({
            "id": "m",
            "supportsReasoning": true,
            "reasoning": {"canDisableThinking": false}
        }));
        assert!(is_thinking_forced(&no_disable));
        assert!(!can_toggle_thinking(&no_disable));

        let toggle = model(json!({
            "id": "m",
            "supportsReasoning": true,
            "reasoning": {"canDisableThinking": true, "defaultEffort": "high"}
        }));
        assert!(!is_thinking_forced(&toggle));
        assert!(can_disable_thinking(&toggle));
        assert!(can_toggle_thinking(&toggle));

        let no_reasoning = model(json!({"id": "m", "supportsReasoning": false}));
        assert!(!can_toggle_thinking(&no_reasoning));
    }

    #[test]
    fn reasoning_settings_resolution_matches_extension() {
        let forced = model(json!({
            "id": "m",
            "supportsReasoning": true,
            "onlyReasoning": true,
            "reasoning": {"defaultEffort": "high", "supportedEfforts": ["low", "high", "max"]}
        }));
        // 强制思考：未指定档位时取 defaultEffort。
        assert_eq!(
            resolve_reasoning_settings(&forced, &ThinkingOverrides::default()),
            ThinkingSettings {
                is_thinking: true,
                reasoning_effort: Some("high".to_string())
            }
        );
        // 覆盖档位需 clamp 到支持列表；请求 none 被忽略并回退默认档位。
        assert_eq!(
            resolve_reasoning_settings(
                &forced,
                &ThinkingOverrides {
                    is_thinking: Some(false),
                    reasoning_effort: Some("medium".to_string())
                }
            )
            .reasoning_effort
            .as_deref(),
            Some("low")
        );
        assert_eq!(
            resolve_reasoning_settings(
                &forced,
                &ThinkingOverrides {
                    is_thinking: None,
                    reasoning_effort: None
                }
            )
            .reasoning_effort
            .as_deref(),
            Some("high")
        );

        let optional = model(json!({
            "id": "m",
            "supportsReasoning": true,
            "reasoning": {"defaultEffort": "high", "supportedEfforts": ["low", "high"]}
        }));
        // 未请求思考且非强制 → 关闭。
        assert_eq!(
            resolve_reasoning_settings(&optional, &ThinkingOverrides::default()),
            ThinkingSettings::default()
        );
        // 请求开启且档位不在支持列表 → clamp。
        let settings = resolve_reasoning_settings(
            &optional,
            &ThinkingOverrides {
                is_thinking: Some(true),
                reasoning_effort: Some("max".to_string()),
            },
        );
        assert!(settings.is_thinking);
        assert_eq!(settings.reasoning_effort.as_deref(), Some("high"));
        assert_eq!(fallback_reasoning_effort(&optional), "high");
    }

    #[test]
    fn reasoning_supplement_only_applies_to_listed_models() {
        let mut listed = model(json!({"id": "gpt-5", "supportsReasoning": true}));
        apply_reasoning_supplement(&mut listed);
        assert_eq!(listed.reasoning_bool("canDisableThinking"), Some(false));
        assert_eq!(listed.reasoning_str("defaultEffort"), Some("high"));
        assert!(is_thinking_forced(&listed));

        let mut custom = model(json!({"id": "my-model", "supportsReasoning": true}));
        apply_reasoning_supplement(&mut custom);
        assert!(custom.reasoning.is_none());
    }

    #[test]
    fn resolve_model_settings_combines_thinking_and_context_selection() {
        let m = model(json!({
            "id": "m",
            "supportsReasoning": true,
            "reasoning": {"defaultEffort": "high", "supportedEfforts": ["low", "high", "max"]},
            "maxInputTokens": 200000,
            "contextWindow": {"supportedLengths": [32000, 128000], "defaultLength": 128000}
        }));
        let settings = resolve_model_settings(
            &m,
            &ThinkingOverrides {
                is_thinking: Some(true),
                reasoning_effort: Some("low".to_string()),
            },
            Some("32K"),
        );
        assert!(settings.is_thinking);
        assert_eq!(settings.reasoning_effort.as_deref(), Some("low"));
        assert_eq!(settings.context_length.as_deref(), Some("32K"));
        assert_eq!(settings.context_tokens, Some(32000));

        // 非法上下文 label 回退默认档位；思考未开启时不带档位。
        let fallback = resolve_model_settings(&m, &ThinkingOverrides::default(), Some("999K"));
        assert!(!fallback.is_thinking);
        assert_eq!(fallback.reasoning_effort, None);
        assert_eq!(fallback.context_length.as_deref(), Some("128K"));
        assert_eq!(fallback.context_tokens, Some(128000));

        // 候选不足 2 个时无上下文选择。
        let no_window = model(json!({"id": "m", "maxInputTokens": 64000}));
        let empty = resolve_model_settings(&no_window, &ThinkingOverrides::default(), None);
        assert_eq!(empty.context_length, None);
        assert_eq!(empty.context_tokens, None);
    }

    #[test]
    fn context_budget_and_choices_match_original() {
        let m = model(json!({
            "id": "m",
            "maxInputTokens": 200000,
            "maxOutputTokens": 8192,
            "contextWindow": {
                "supportedLengths": [128000, 32000, 32000, 1000000, 0],
                "defaultLength": 32000
            }
        }));
        assert_eq!(resolve_context_window_lengths(&m), vec![32000, 128000]);
        let resolution = resolve_model_context_window(&m);
        let labels: Vec<&str> = resolution
            .choices
            .iter()
            .map(|choice| choice.label.as_str())
            .collect();
        assert_eq!(labels, vec!["32K", "128K"]);
        assert_eq!(resolution.default_label.as_deref(), Some("32K"));
        assert_eq!(resolution.default_tokens, Some(32000));
        assert_eq!(
            resolve_effective_context_tokens(&m, Some("128K")),
            Some(128000)
        );
        assert_eq!(
            resolve_effective_context_tokens(&m, Some("999K")),
            Some(32000)
        );

        // 预算优先级：override → defaultLength → 升序首项 → maxInputTokens。
        let window = m.context_window.as_ref();
        assert_eq!(
            resolve_effective_context_budget(Some(128000), window, Some(200000)),
            Some(128000)
        );
        assert_eq!(
            resolve_effective_context_budget(Some(999999), window, Some(200000)),
            Some(32000)
        );
        assert_eq!(resolve_session_context_budget(None, &m), Some(32000));

        // 只有 1 个候选时不可选，退到 maxInputTokens。
        let single = model(json!({
            "id": "m",
            "maxInputTokens": 64000,
            "contextWindow": {"supportedLengths": [32000], "defaultLength": 32000}
        }));
        assert!(resolve_model_context_window(&single).choices.is_empty());
        assert_eq!(resolve_session_context_budget(None, &single), Some(64000));

        // 候选不足 2 个时 override/defaultLength 不算合法预算。
        let no_window = model(json!({"id": "m", "maxInputTokens": 64000}));
        assert_eq!(
            resolve_effective_context_budget(
                Some(32000),
                no_window.context_window.as_ref(),
                no_window.max_input_tokens
            ),
            Some(64000)
        );
        assert!(is_context_window_supported(&m, 128000));
        assert!(!is_context_window_supported(&m, 1000000));
    }

    #[test]
    fn context_length_labels_match_original_formatting() {
        assert_eq!(format_tokens_as_context_length(1000).as_deref(), Some("1K"));
        assert_eq!(
            format_tokens_as_context_length(1500).as_deref(),
            Some("1.5K")
        );
        assert_eq!(
            format_tokens_as_context_length(32000).as_deref(),
            Some("32K")
        );
        assert_eq!(
            format_tokens_as_context_length(1_000_000).as_deref(),
            Some("1M")
        );
        assert_eq!(
            format_tokens_as_context_length(2_500_000).as_deref(),
            Some("2.5M")
        );
        assert_eq!(format_tokens_as_context_length(999).as_deref(), Some("999"));
        assert_eq!(format_tokens_as_context_length(0), None);
    }

    #[test]
    fn max_output_tokens_validation_and_env_override_match_original() {
        assert_eq!(validate_max_tokens("abc").status, MaxTokensStatus::Invalid);
        assert_eq!(validate_max_tokens("0").status, MaxTokensStatus::Invalid);
        assert_eq!(validate_max_tokens("-5").effective, 0);
        let capped = validate_max_tokens("200000");
        assert_eq!(capped.status, MaxTokensStatus::Capped);
        assert_eq!(capped.effective, 100000);
        assert_eq!(validate_max_tokens(" 32000abc").effective, 32000);
        assert_eq!(validate_max_tokens("8192").status, MaxTokensStatus::Valid);

        // 模型配置优先，目录回退可关闭。
        assert_eq!(
            get_max_output_tokens(Some(4096), Some(8192), true, None),
            Some(4096)
        );
        assert_eq!(
            get_max_output_tokens(None, Some(8192), true, None),
            Some(8192)
        );
        assert_eq!(get_max_output_tokens(None, Some(8192), false, None), None);
        // 环境变量有效：有基础值取 min，无基础值直接用。
        assert_eq!(
            get_max_output_tokens(Some(4096), None, false, Some("20000")),
            Some(4096)
        );
        assert_eq!(
            get_max_output_tokens(Some(64000), None, false, Some("30000")),
            Some(30000)
        );
        assert_eq!(
            get_max_output_tokens(None, None, false, Some("30000")),
            Some(30000)
        );
        // 环境变量超上限被截断到 100000，再与基础值取 min。
        assert_eq!(
            get_max_output_tokens(Some(200000), None, false, Some("200000")),
            Some(100000)
        );
        // 环境变量无效则忽略，空字符串视为未设置。
        assert_eq!(
            get_max_output_tokens(Some(4096), None, false, Some("abc")),
            Some(4096)
        );
        assert_eq!(
            get_max_output_tokens(Some(4096), None, false, Some("")),
            Some(4096)
        );
    }

    #[test]
    fn overflow_risk_uses_input_plus_output_against_budget() {
        assert!(is_context_window_overflow_risk(
            9000,
            Some(16000),
            Some(8000)
        ));
        assert!(!is_context_window_overflow_risk(
            7000,
            Some(16000),
            Some(8000)
        ));
        assert!(!is_context_window_overflow_risk(9000, None, Some(8000)));
        assert!(!is_context_window_overflow_risk(9000, Some(0), Some(8000)));
        assert!(!is_context_window_overflow_risk(9000, Some(16000), Some(0)));
    }

    #[test]
    fn temperature_image_and_tool_rules_match_original() {
        let configured = model(json!({
            "id": "m",
            "temperature": 0.3,
            "supportsImages": false,
            "supportsToolCall": false
        }));
        assert_eq!(resolve_model_temperature(&configured, true), Some(0.3));

        let custom_missing = model(json!({"id": "m"}));
        assert_eq!(resolve_model_temperature(&custom_missing, true), None);
        assert_eq!(
            resolve_model_temperature(&custom_missing, false),
            Some(DEFAULT_TEMPERATURE)
        );
        assert_eq!(get_image_input_mode(None), ImageInputMode::Omit);
        assert_eq!(
            get_image_input_mode(Some(&configured)),
            ImageInputMode::Omit
        );
        assert_eq!(
            get_image_input_mode(Some(&custom_missing)),
            ImageInputMode::Direct
        );
        assert!(!is_model_tool_capable(&configured));
        assert!(is_model_tool_capable(&custom_missing));
        assert!(should_strip_tool_definitions(&configured, true, false));
        assert!(!should_strip_tool_definitions(&configured, false, false));
        assert!(!should_strip_tool_definitions(&configured, true, true));
        assert!(!should_strip_tool_definitions(&custom_missing, true, false));
    }

    #[test]
    fn prepare_body_flattens_images_and_strips_tools_for_disabled_capabilities() {
        let m = model(json!({
            "id": "m",
            "supportsImages": false,
            "supportsToolCall": false
        }));
        let mut body = json!({
            "model": "m",
            "messages": [
                {"role": "user", "content": [
                    {"type": "text", "text": "看图"},
                    {"type": "image_url", "image_url": {"url": "data:..."}}
                ]},
                {"role": "assistant", "content": "纯文本"}
            ],
            "tools": [{"type": "function", "function": {"name": "echo"}}],
            "tool_choice": "auto"
        });
        let result = prepare_chat_completions_body(&mut body, &m, true, false);
        assert_eq!(
            result,
            ChatBodyCompat {
                changed: true,
                images_flattened: true,
                tools_stripped: true
            }
        );
        assert_eq!(body["messages"][0]["content"], "看图");
        assert_eq!(body["messages"][1]["content"], "纯文本");
        assert!(body.get("tools").is_none());
        assert!(body.get("tool_choice").is_none());

        // 非自定义请求或能力未关闭时不做处理。
        let m_enabled = model(json!({"id": "m", "supportsImages": true, "supportsToolCall": true}));
        let mut body2 = json!({
            "messages": [{"role": "user", "content": [{"type": "text", "text": "hi"}]}],
            "tools": []
        });
        let result2 = prepare_chat_completions_body(&mut body2, &m_enabled, true, false);
        assert!(!result2.changed);
        assert!(body2["messages"][0]["content"].is_array());
    }
}
