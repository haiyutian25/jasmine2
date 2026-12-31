//! 自定义模型能力配置与运行时控制。
//!
//! 对齐 CodeBuddy 原始实现（扩展 `LocalCustomModelCore` / `normalizeLocalCustomModel`
//! 与 harness `configureModelConfig` / `configureThinkingSettings` / `prepareChatCompletionsBody`
//! 等），提供：
//! - 自定义模型字段白名单与规范化（工具调用、图片、推理、推理档位、输入/输出长度、温度）；
//! - `models.json` 读写（默认 `~/.codebuddy/models.json`，workbuddy 产品为 `~/.workbuddy/models.json`）；
//! - 运行时控制规则：推理开关/档位 clamp、上下文长度解析与预算、最大输入/输出 token 校验、
//!   温度解析、图片输入模式、工具调用开关与请求体兼容处理。

pub mod capabilities;
pub mod model;
pub mod store;

pub use capabilities::{
    ChatBodyCompat, ContextWindowChoice, ContextWindowResolution, DEFAULT_TEMPERATURE,
    ENV_CODEBUDDY_CODE_MAX_OUTPUT_TOKENS, ImageInputMode, MAX_OUTPUT_TOKENS_LIMIT, MaxTokensStatus,
    MaxTokensValidation, ModelRuntimeSettings, ThinkingOverrides, ThinkingSettings,
    VALID_REASONING_EFFORTS, apply_reasoning_supplement, can_disable_thinking, can_toggle_thinking,
    clamp_effort_to_supported, fallback_reasoning_effort, format_tokens_as_context_length,
    get_image_input_mode, get_max_output_tokens, is_context_window_overflow_risk,
    is_context_window_supported, is_model_tool_capable, is_thinking_forced,
    normalize_reasoning_effort, normalize_supported_context_windows, prepare_chat_completions_body,
    resolve_context_window_lengths, resolve_default_effort, resolve_effective_context_budget,
    resolve_effective_context_tokens, resolve_max_output_tokens, resolve_model_context_window,
    resolve_model_settings, resolve_model_temperature, resolve_reasoning_settings,
    resolve_session_context_budget, resolve_supported_efforts, should_strip_tool_definitions,
    validate_max_tokens,
};
pub use model::{
    CompactionSettings, CustomModel, ModelConfigError, ModelContextWindow,
    normalize_local_custom_model,
};
pub use store::{
    CUSTOM_LOCAL_MODEL_PREFIX, CustomModelsFile, LocalCustomModelStore, LocalCustomModels,
    MODEL_TAG_CUSTOM, ModelStoreError, SaveCustomModelRequest, USER_DATA_DIR_NAME,
    WORKBUDDY_USER_DATA_DIR_NAME, local_custom_models_file_path, strip_custom_local_model_prefix,
};
