//! 会话执行：ReAct 循环、工具调度、参数校验、能力推导与权限强制、取消、输出隔离与截断。

use crate::provider::{ChatRequest, ChatSink, ModelError, ModelProvider};
use crate::registry::ToolRegistry;
use agent_core::artifact::FORMAT_VERSION;
use agent_core::capability::permissions_allow;
use agent_core::schema::validate_instance;
use agent_core::tool::{ToolContext, ToolError, ToolHandler, ToolOutput};
use agent_core::{Artifact, CancelToken, Json};
use agent_protocol::{
    Message, ProviderError, ProviderProtocol, TokenUsage, ToolCall, TurnMetrics, TurnObserver,
    now_millis,
};
use std::cell::Cell;
use std::fmt;
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant};

/// 工具输出进入上下文的单条上限（估算 token 数）；由 runtime 统一截断并标注。
pub const MAX_TOOL_OUTPUT_TOKENS: usize = 2000;

/// 单个工具执行的默认超时。
pub const DEFAULT_TOOL_TIMEOUT_MS: u64 = 60_000;

const ISOLATION_OPEN: &str = "[tool_result untrusted=\"true\" source=\"tool:{name}\"]";
const ISOLATION_CLOSE: &str = "[/tool_result]";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RuntimeError {
    pub code: String,
    pub message: String,
}

impl RuntimeError {
    pub fn new(code: &str, message: impl Into<String>) -> Self {
        Self {
            code: code.to_string(),
            message: message.into(),
        }
    }
}

impl fmt::Display for RuntimeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "[{}] {}", self.code, self.message)
    }
}

impl std::error::Error for RuntimeError {}

/// 会话事件回调：由 FFI 适配到 Kotlin。
pub trait SessionListener: Send + Sync {
    fn on_text_delta(&self, text: &str);
    /// 推理模型的思考增量；与正文分开推送，不进入 assistant 消息内容。
    fn on_reasoning_delta(&self, _text: &str) {}
    fn on_tool_call(&self, name: &str, arguments: &str);
    fn on_tool_result(&self, name: &str, output: &str, truncated: bool, is_error: bool);
    /// 发生一次重试（`layer` 为 `request` / `stream`）。
    fn on_retry(&self, _attempt: u32, _delay_ms: u64, _layer: &str) {}
}

/// 会话历史增量持久化端口：上下文每次追加消息后同步回调（含用户消息、工具调用与结果、最终回答）。
/// 对齐 codex rollout 的逐项写入：进行中的会话即使中途失败/取消/进程被杀，已产生的消息也已落盘。
pub trait HistorySink: Send + Sync {
    fn on_messages(&self, messages: &[Message]);
}

/// 把模型流式回调接到会话监听器上。
struct SessionSink<'a> {
    listener: &'a dyn SessionListener,
    started: Instant,
    first_token_ms: &'a Cell<Option<u64>>,
    retries: &'a Cell<u32>,
    /// 本轮模型调用产生的思考内容原文（用于助手消息历史回传）。
    reasoning: String,
}

impl SessionSink<'_> {
    fn note_first_token(&self) {
        if self.first_token_ms.get().is_none() {
            self.first_token_ms
                .set(Some(self.started.elapsed().as_millis() as u64));
        }
    }
}

impl ChatSink for SessionSink<'_> {
    fn on_text(&mut self, text: &str) {
        self.note_first_token();
        self.listener.on_text_delta(text);
    }

    fn on_reasoning(&mut self, text: &str) {
        self.note_first_token();
        self.reasoning.push_str(text);
        self.listener.on_reasoning_delta(text);
    }

    fn on_retry(&mut self, attempt: u32, delay_ms: u64, layer: &str) {
        self.retries.set(self.retries.get().saturating_add(1));
        self.listener.on_retry(attempt, delay_ms, layer);
    }
}

/// 运行时配置：模型协议、端点、凭据与模型名，均由运行时提供，不进入装配产物与指纹。
#[derive(Debug, Clone, Default)]
pub struct RuntimeConfig {
    /// `openai` / `anthropic` / `gemini`；留空按 OpenAI 兼容处理。
    pub protocol: Option<String>,
    /// OpenAI 端点选择：`chat`（缺省）/ `chat-completions` 走 `/chat/completions`，
    /// `responses` 走 `/responses`；其它协议忽略该字段。
    pub api: Option<String>,
    pub base_url: String,
    pub api_key: String,
    pub model: String,
    /// 思考强度档位（由供应商配置选择，例如 DeepSeek 的 none/low/high/max）；为空不指定。
    pub reasoning_effort: Option<String>,
    /// 自定义模型能力配置（来自 `models.json`）：工具调用、图片、推理档位、输入/输出长度、温度。
    pub model_config: Option<agent_models::CustomModel>,
    /// 单个工具执行超时（毫秒）；未配置时使用 [`DEFAULT_TOOL_TIMEOUT_MS`]。
    pub tool_timeout_ms: Option<u64>,
}

/// 校验内嵌产物：解析 → 格式版本 → 指纹复算。
pub fn verify_artifact(bytes: &[u8]) -> Result<Artifact, RuntimeError> {
    let artifact = Artifact::parse_bytes(bytes).map_err(|error| {
        RuntimeError::new("E_ARTIFACT_FORMAT", format!("产物解析失败：{error}"))
    })?;
    if artifact.format_version != FORMAT_VERSION {
        return Err(RuntimeError::new(
            "E_ARTIFACT_FORMAT",
            format!(
                "不支持的产物格式版本 {}（运行时支持 {}）",
                artifact.format_version, FORMAT_VERSION
            ),
        ));
    }
    artifact
        .verify_fingerprint()
        .map_err(|error| RuntimeError::new("E_ARTIFACT_FINGERPRINT", error))?;
    Ok(artifact)
}

/// 会话启动前置检查：组合是否含 Model 模块、协议是否受支持、凭据/端点/模型是否已配置。
pub fn check_session_ready(
    artifact: &Artifact,
    config: &RuntimeConfig,
) -> Result<(), RuntimeError> {
    let Some(model) = &artifact.model_decl else {
        return Err(RuntimeError::new(
            "E_NO_MODEL",
            "当前组合不含 Model 模块，无法发起对话。请向 preset 加入 Model 模块（如 model-chat）并重新装配。",
        ));
    };
    let protocol_name = config
        .protocol
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .unwrap_or("openai");
    let Some(protocol) = ProviderProtocol::parse(protocol_name) else {
        return Err(RuntimeError::new(
            "E_MODEL_PROTOCOL_UNSUPPORTED",
            format!(
                "模型协议 {protocol_name} 不受当前运行时支持，支持的协议：openai、anthropic、gemini"
            ),
        ));
    };
    if !model
        .protocols
        .iter()
        .any(|item| item.eq_ignore_ascii_case(protocol.as_str()))
    {
        return Err(RuntimeError::new(
            "E_MODEL_PROTOCOL_UNSUPPORTED",
            format!(
                "当前组合的 Model 模块不支持协 {protocol_name}，其声明的协议：{}",
                model.protocols.join("、")
            ),
        ));
    }
    if config.api_key.trim().is_empty() {
        return Err(RuntimeError::new(
            "E_NO_CREDENTIAL",
            format!(
                "未配置模型凭据（{}）。请配置凭据后重试；凭据属于运行时配置，不进入装配产物。",
                model.credential
            ),
        ));
    }
    if config.base_url.trim().is_empty()
        || (!config.base_url.starts_with("http://") && !config.base_url.starts_with("https://"))
    {
        return Err(RuntimeError::new(
            "E_MODEL_CONFIG",
            "模型端点 base_url 未配置或不合法（需以 http:// 或 https:// 开头）",
        ));
    }
    if config.model.trim().is_empty() {
        return Err(RuntimeError::new("E_MODEL_CONFIG", "模型名 model 未配置"));
    }
    Ok(())
}

/// 运行一次会话。成功返回 `Ok(())`；取消与模型错误以结构化错误返回。
pub fn run_session(
    artifact: &Artifact,
    registry: &ToolRegistry,
    provider: &dyn ModelProvider,
    config: &RuntimeConfig,
    user_prompt: &str,
    listener: &dyn SessionListener,
    cancel: &CancelToken,
) -> Result<(), RuntimeError> {
    run_session_with_observer(
        artifact,
        registry,
        provider,
        config,
        user_prompt,
        listener,
        None,
        cancel,
    )
}

/// 带轮次观测的会话执行：每轮上报耗时、首 token 时间、token 用量、重试与工具调用次数。
#[allow(clippy::too_many_arguments)]
pub fn run_session_with_observer(
    artifact: &Artifact,
    registry: &ToolRegistry,
    provider: &dyn ModelProvider,
    config: &RuntimeConfig,
    user_prompt: &str,
    listener: &dyn SessionListener,
    observer: Option<&dyn TurnObserver>,
    cancel: &CancelToken,
) -> Result<(), RuntimeError> {
    run_session_with_history(
        artifact,
        registry,
        provider,
        config,
        &[],
        user_prompt,
        listener,
        observer,
        cancel,
    )
}

/// 会话执行结果：包含运行结果与完整对话消息（system + 历史 + 本轮新增，
/// 供上层会话存储按会话回写）。
#[derive(Debug, Clone)]
pub struct SessionOutcome {
    pub result: Result<(), RuntimeError>,
    pub messages: Vec<Message>,
    /// 最近一次模型调用返回的 token 用量（用于上下文用量统计的 used）。
    pub latest_usage: Option<TokenUsage>,
}

/// 带结构化历史与观测的会话执行：历史消息按协议原样回灌（支持 assistant tool_calls
/// 与 tool 结果），不做裁剪或压缩。
#[allow(clippy::too_many_arguments)]
pub fn run_session_with_history(
    artifact: &Artifact,
    registry: &ToolRegistry,
    provider: &dyn ModelProvider,
    config: &RuntimeConfig,
    history: &[Message],
    user_prompt: &str,
    listener: &dyn SessionListener,
    observer: Option<&dyn TurnObserver>,
    cancel: &CancelToken,
) -> Result<(), RuntimeError> {
    run_session_with_history_collect(
        artifact,
        registry,
        provider,
        config,
        history,
        user_prompt,
        listener,
        observer,
        cancel,
    )
    .result
}

/// 与 [`run_session_with_history`] 相同，但额外返回完整对话消息，便于运行时持久化。
#[allow(clippy::too_many_arguments)]
pub fn run_session_with_history_collect(
    artifact: &Artifact,
    registry: &ToolRegistry,
    provider: &dyn ModelProvider,
    config: &RuntimeConfig,
    history: &[Message],
    user_prompt: &str,
    listener: &dyn SessionListener,
    observer: Option<&dyn TurnObserver>,
    cancel: &CancelToken,
) -> SessionOutcome {
    run_session_with_history_inner(
        artifact,
        registry,
        provider,
        config,
        history,
        user_prompt,
        listener,
        observer,
        cancel,
        None,
    )
}

/// 带结构化历史、观测与增量持久化的会话执行：每追加一条上下文消息都会回调 [`HistorySink`]。
#[allow(clippy::too_many_arguments)]
pub fn run_session_with_history_persisting(
    artifact: &Artifact,
    registry: &ToolRegistry,
    provider: &dyn ModelProvider,
    config: &RuntimeConfig,
    history: &[Message],
    user_prompt: &str,
    listener: &dyn SessionListener,
    observer: Option<&dyn TurnObserver>,
    cancel: &CancelToken,
    history_sink: &dyn HistorySink,
) -> SessionOutcome {
    run_session_with_history_inner(
        artifact,
        registry,
        provider,
        config,
        history,
        user_prompt,
        listener,
        observer,
        cancel,
        Some(history_sink),
    )
}

#[allow(clippy::too_many_arguments)]
fn run_session_with_history_inner(
    artifact: &Artifact,
    registry: &ToolRegistry,
    provider: &dyn ModelProvider,
    config: &RuntimeConfig,
    history: &[Message],
    user_prompt: &str,
    listener: &dyn SessionListener,
    observer: Option<&dyn TurnObserver>,
    cancel: &CancelToken,
    history_sink: Option<&dyn HistorySink>,
) -> SessionOutcome {
    let mut messages = Vec::new();
    if cancel.is_cancelled() {
        return SessionOutcome {
            result: Err(RuntimeError::new("E_CANCELLED", "会话已取消")),
            messages,
            latest_usage: None,
        };
    }
    if let Err(error) = check_session_ready(artifact, config) {
        return SessionOutcome {
            result: Err(error),
            messages,
            latest_usage: None,
        };
    }
    for tool in &artifact.tools {
        if registry.handler(&tool.name).is_none() {
            return SessionOutcome {
                result: Err(RuntimeError::new(
                    "E_TOOL_NOT_FOUND",
                    format!("工具 {} 未在运行期注册表中注册处理器", tool.name),
                )),
                messages,
                latest_usage: None,
            };
        }
    }

    let started = Instant::now();
    let turn_id = now_millis();
    if let Some(observer) = observer {
        observer.on_turn_started(turn_id, user_prompt.chars().count());
    }

    let first_token_ms = Cell::new(None);
    let retries = Cell::new(0u32);
    let mut accum = TurnAccum::default();
    let result = execute_session(
        artifact,
        registry,
        provider,
        config,
        history,
        user_prompt,
        listener,
        &first_token_ms,
        &retries,
        started,
        &mut accum,
        &mut messages,
        cancel,
        history_sink,
    );

    let latency_ms = started.elapsed().as_millis() as u64;
    accum.retries = retries.get();
    if let Some(observer) = observer {
        match &result {
            Ok(()) => observer.on_turn_completed(turn_id, latency_ms, accum.usage),
            Err(failure) => observer.on_turn_failed(turn_id, latency_ms, &failure.provider),
        }
        let metrics = TurnMetrics {
            turn_id,
            latency_ms,
            first_token_ms: first_token_ms.get(),
            prompt_tokens: accum.usage.map(|usage| usage.prompt_tokens).unwrap_or(0),
            completion_tokens: accum
                .usage
                .map(|usage| usage.completion_tokens)
                .unwrap_or(0),
            cached_prompt_tokens: accum
                .usage
                .map(|usage| usage.cached_prompt_tokens)
                .unwrap_or(0),
            cache_write_prompt_tokens: accum
                .usage
                .map(|usage| usage.cache_write_prompt_tokens)
                .unwrap_or(0),
            reasoning_tokens: accum.usage.map(|usage| usage.reasoning_tokens).unwrap_or(0),
            has_usage: accum.usage.is_some(),
            retries: accum.retries,
            model_calls: accum.model_calls,
            tool_calls: accum.tool_calls,
            success: result.is_ok(),
        };
        observer.on_turn_metrics(&metrics);
    }
    SessionOutcome {
        result: result.map_err(|failure| failure.error),
        messages,
        latest_usage: accum.latest_usage,
    }
}

struct Failure {
    error: RuntimeError,
    provider: ProviderError,
}

impl Failure {
    fn runtime(error: RuntimeError) -> Self {
        let provider = if error.code == "E_CANCELLED" {
            ProviderError::Cancelled
        } else {
            ProviderError::Runtime(error.message.clone())
        };
        Self { error, provider }
    }
}

#[derive(Default)]
struct TurnAccum {
    usage: Option<TokenUsage>,
    latest_usage: Option<TokenUsage>,
    retries: u32,
    model_calls: u32,
    tool_calls: u32,
}

impl TurnAccum {
    fn merge_usage(&mut self, usage: Option<TokenUsage>) {
        if let Some(next) = usage {
            self.latest_usage = Some(next);
            let current = self.usage.unwrap_or_default();
            self.usage = Some(current.accumulate(Some(next)));
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn execute_session(
    artifact: &Artifact,
    registry: &ToolRegistry,
    provider: &dyn ModelProvider,
    config: &RuntimeConfig,
    history: &[Message],
    user_prompt: &str,
    listener: &dyn SessionListener,
    first_token_ms: &Cell<Option<u64>>,
    retries: &Cell<u32>,
    started: Instant,
    accum: &mut TurnAccum,
    out_messages: &mut Vec<Message>,
    cancel: &CancelToken,
    history_sink: Option<&dyn HistorySink>,
) -> Result<(), Failure> {
    out_messages.clear();
    out_messages.push(Message::system(&artifact.prompt));
    out_messages.extend_from_slice(history);
    out_messages.push(Message::user(user_prompt));
    notify_history(out_messages, history_sink);
    let max_iterations = artifact.loop_decl.max_iterations.max(1);
    let tool_timeout =
        Duration::from_millis(config.tool_timeout_ms.unwrap_or(DEFAULT_TOOL_TIMEOUT_MS));

    for _ in 0..max_iterations {
        if cancel.is_cancelled() {
            return Err(Failure::runtime(RuntimeError::new(
                "E_CANCELLED",
                "会话已取消",
            )));
        }
        let request = ChatRequest {
            messages: out_messages.clone(),
            tools: artifact.tools.clone(),
            reasoning_effort: config.reasoning_effort.clone(),
        };
        let mut sink = SessionSink {
            listener,
            started,
            first_token_ms,
            retries,
            reasoning: String::new(),
        };
        let response = match provider.complete(&request, cancel, &mut sink) {
            Ok(response) => response,
            Err(error) => {
                if let Some(usage) = error.token_usage() {
                    accum.merge_usage(Some(usage));
                }
                let runtime_error = map_model_error(error.clone(), cancel);
                return Err(Failure {
                    error: runtime_error,
                    provider: error,
                });
            }
        };
        let reasoning_text = std::mem::take(&mut sink.reasoning);
        accum.model_calls += 1;
        accum.merge_usage(response.usage);
        if cancel.is_cancelled() {
            return Err(Failure::runtime(RuntimeError::new(
                "E_CANCELLED",
                "会话已取消",
            )));
        }
        if response.tool_calls.is_empty() {
            if !response.content.is_empty() {
                let mut assistant = Message::assistant(response.content.clone());
                if !reasoning_text.is_empty() {
                    assistant.reasoning_content = Some(reasoning_text);
                }
                out_messages.push(assistant);
                notify_history(out_messages, history_sink);
            }
            return Ok(());
        }
        let mut assistant = Message::assistant_with_tool_calls(
            response.content.clone(),
            response.tool_calls.clone(),
        );
        if !reasoning_text.is_empty() {
            assistant.reasoning_content = Some(reasoning_text);
        }
        out_messages.push(assistant);
        notify_history(out_messages, history_sink);
        for call in &response.tool_calls {
            if cancel.is_cancelled() {
                return Err(Failure::runtime(RuntimeError::new(
                    "E_CANCELLED",
                    "会话已取消",
                )));
            }
            listener.on_tool_call(&call.name, &call.arguments);
        }
        // 同一轮多个工具调用并行执行；结果按调用顺序回灌上下文并回调监听器。
        let outcomes = execute_tool_calls(
            artifact,
            registry,
            &response.tool_calls,
            cancel,
            tool_timeout,
        )
        .map_err(Failure::runtime)?;
        for (call, outcome) in response.tool_calls.iter().zip(outcomes) {
            accum.tool_calls += 1;
            listener.on_tool_result(
                &call.name,
                &outcome.display,
                outcome.truncated,
                outcome.is_error,
            );
            let isolated = isolate_tool_output(&call.name, &outcome.model_body, outcome.truncated);
            out_messages.push(Message::tool_result(call.id.clone(), isolated));
            notify_history(out_messages, history_sink);
        }
    }

    if cancel.is_cancelled() {
        return Err(Failure::runtime(RuntimeError::new(
            "E_CANCELLED",
            "会话已取消",
        )));
    }
    Err(Failure::runtime(RuntimeError::new(
        "E_MAX_ITERATIONS",
        format!("已达到最大迭代数 {max_iterations}，会话终止"),
    )))
}

/// 估算文本 token 数：ASCII 每 4 字符约 1 token，非 ASCII（中文等）每字符 1 token。
pub fn estimate_tokens(text: &str) -> usize {
    let mut tokens = 0usize;
    let mut ascii_run = 0usize;
    for ch in text.chars() {
        if ch.is_ascii() {
            ascii_run += 1;
        } else {
            tokens += ascii_run.div_ceil(4) + 1;
            ascii_run = 0;
        }
    }
    tokens + ascii_run.div_ceil(4)
}

/// 按估算 token 上限截断文本，返回截断后的内容与是否发生截断。
pub fn truncate_tokens(text: &str, max_tokens: usize) -> (String, bool) {
    if estimate_tokens(text) <= max_tokens {
        return (text.to_string(), false);
    }
    let mut out = String::new();
    let mut tokens = 0usize;
    let mut ascii_run = 0usize;
    for ch in text.chars() {
        let (new_tokens, new_ascii_run) = if ch.is_ascii() {
            let run = ascii_run + 1;
            (tokens + run.div_ceil(4) - ascii_run.div_ceil(4), run)
        } else {
            (tokens + ascii_run.div_ceil(4) + 1, 0)
        };
        if new_tokens > max_tokens {
            break;
        }
        out.push(ch);
        tokens = new_tokens;
        ascii_run = new_ascii_run;
    }
    (out, true)
}

fn map_model_error(error: ModelError, cancel: &CancelToken) -> RuntimeError {
    if cancel.is_cancelled() {
        return RuntimeError::new("E_CANCELLED", "会话已取消");
    }
    match error {
        ProviderError::Cancelled => RuntimeError::new("E_CANCELLED", "会话已取消"),
        ProviderError::Config(message) => RuntimeError::new("E_MODEL_CONFIG", message),
        ProviderError::Transport(message) => RuntimeError::new("E_MODEL_UNAVAILABLE", message),
        ProviderError::Http { status, body } => {
            let code = if status == 429 {
                "E_MODEL_RATE_LIMITED"
            } else {
                "E_MODEL_UNAVAILABLE"
            };
            RuntimeError::new(code, format!("模型接口返回 HTTP {status}：{body}"))
        }
        ProviderError::RateLimitExceeded {
            message,
            retry_after_ms,
        } => {
            let suffix = retry_after_ms
                .map(|ms| format!("（建议 {ms}ms 后重试）"))
                .unwrap_or_default();
            RuntimeError::new(
                "E_MODEL_RATE_LIMITED",
                format!("模型接口触发限流：{message}{suffix}"),
            )
        }
        ProviderError::ServerOverloaded { message, .. } => {
            RuntimeError::new("E_MODEL_OVERLOADED", format!("模型服务过载：{message}"))
        }
        ProviderError::ContextWindowExceeded(message) => RuntimeError::new(
            "E_MODEL_CONTEXT_LIMIT",
            format!("上下文超出模型窗口上限：{message}"),
        ),
        ProviderError::ResponseIncomplete { reason, .. } => {
            RuntimeError::new("E_MODEL_INCOMPLETE", format!("模型回复不完整（{reason}）"))
        }
        ProviderError::ContentFilter => {
            RuntimeError::new("E_MODEL_CONTENT_FILTER", "模型回复被内容安全策略拦截")
        }
        ProviderError::ContentPolicyViolation(message) => RuntimeError::new(
            "E_MODEL_CONTENT_POLICY",
            format!("模型请求违反内容策略：{message}"),
        ),
        ProviderError::QuotaExceeded(message) => RuntimeError::new(
            "E_MODEL_QUOTA_EXCEEDED",
            format!("模型配额已用尽：{message}"),
        ),
        ProviderError::Stream(message) => {
            RuntimeError::new("E_MODEL_STREAM", format!("模型流中断：{message}"))
        }
        ProviderError::InvalidRequest(message) => RuntimeError::new(
            "E_MODEL_INVALID_REQUEST",
            format!("模型请求被拒绝：{message}"),
        ),
        ProviderError::Decode(message) => RuntimeError::new("E_MODEL_PROTOCOL", message),
        ProviderError::Runtime(message) => RuntimeError::new("E_RUNTIME_INTERNAL", message),
    }
}

struct ToolOutcome {
    display: String,
    model_body: String,
    truncated: bool,
    is_error: bool,
}

fn success_outcome(content: &str) -> ToolOutcome {
    let (body, truncated) = truncate_tokens(content, MAX_TOOL_OUTPUT_TOKENS);
    ToolOutcome {
        display: body.clone(),
        model_body: body,
        truncated,
        is_error: false,
    }
}

fn error_outcome(error: ToolError) -> ToolOutcome {
    let structured = Json::obj([
        ("ok", Json::Bool(false)),
        ("error_code", Json::str(error.code())),
        ("error", Json::str(error.to_string())),
    ])
    .canonical_string();
    ToolOutcome {
        display: structured.clone(),
        model_body: structured,
        truncated: false,
        is_error: true,
    }
}

/// 并行执行一组工具调用：每个工具拿到独立子取消令牌，拥有独立超时；
/// 任一工具超时只把该工具标记为超时错误，不影响其余工具与会话。
fn execute_tool_calls(
    artifact: &Artifact,
    registry: &ToolRegistry,
    calls: &[ToolCall],
    cancel: &CancelToken,
    tool_timeout: Duration,
) -> Result<Vec<ToolOutcome>, RuntimeError> {
    struct Pending {
        receiver: mpsc::Receiver<Result<ToolOutput, ToolError>>,
        child: CancelToken,
        deadline: Instant,
    }

    let mut immediate: Vec<Option<ToolOutcome>> = Vec::with_capacity(calls.len());
    let mut pending: Vec<Option<Pending>> = Vec::with_capacity(calls.len());
    let mut children: Vec<CancelToken> = Vec::with_capacity(calls.len());

    for call in calls {
        let Some(spec) = artifact.tools.iter().find(|tool| tool.name == call.name) else {
            for child in &children {
                child.cancel();
            }
            return Err(RuntimeError::new(
                "E_TOOL_NOT_FOUND",
                format!("模型请求了产物中不存在的工具：{}", call.name),
            ));
        };
        let Some(handler) = registry.handler(&call.name).cloned() else {
            for child in &children {
                child.cancel();
            }
            return Err(RuntimeError::new(
                "E_TOOL_NOT_FOUND",
                format!("工具 {} 未在运行期注册表中注册处理器", call.name),
            ));
        };
        let prepared: Result<Json, ToolError> = (|| {
            if cancel.is_cancelled() {
                return Err(ToolError::Cancelled);
            }
            let arguments_text = if call.arguments.trim().is_empty() {
                "{}"
            } else {
                call.arguments.trim()
            };
            let arguments = Json::parse(arguments_text).map_err(|error| {
                ToolError::InvalidArguments(format!("工具参数不是合法 JSON：{error}"))
            })?;
            validate_instance(&spec.parameters, &arguments)
                .map_err(|errors| ToolError::InvalidArguments(errors.join("；")))?;
            // 能力推导函数属于模块可信代码，由 runtime 在工具执行入口调用。
            let required = handler.capabilities(&arguments)?;
            for capability in &required {
                if !permissions_allow(&artifact.permissions, capability) {
                    return Err(ToolError::PermissionDenied(format!(
                        "能力 {capability} 未被组合权限授予"
                    )));
                }
            }
            Ok(arguments)
        })();
        match prepared {
            Ok(arguments) => {
                let child = cancel.child();
                let child_for_thread = child.clone();
                children.push(child.clone());
                let (sender, receiver) = mpsc::channel();
                thread::spawn(move || {
                    let context = ToolContext {
                        cancel: &child_for_thread,
                    };
                    let result = handler.execute(&arguments, &context);
                    let _ = sender.send(result);
                });
                immediate.push(None);
                pending.push(Some(Pending {
                    receiver,
                    child,
                    deadline: Instant::now() + tool_timeout,
                }));
            }
            Err(error) => {
                immediate.push(Some(error_outcome(error)));
                pending.push(None);
            }
        }
    }

    let timeout_ms = tool_timeout.as_millis() as u64;
    let mut outcomes = Vec::with_capacity(calls.len());
    for index in 0..calls.len() {
        if let Some(outcome) = immediate[index].take() {
            outcomes.push(outcome);
            continue;
        }
        let Some(pending_call) = pending[index].take() else {
            continue;
        };
        match wait_for_tool(
            &pending_call.receiver,
            pending_call.deadline,
            timeout_ms,
            cancel,
            &pending_call.child,
        ) {
            Ok(output) => outcomes.push(success_outcome(&output.content)),
            Err(ToolError::Cancelled) => {
                for child in &children {
                    child.cancel();
                }
                return Err(RuntimeError::new("E_CANCELLED", "会话已取消"));
            }
            Err(ToolError::Timeout(ms)) => outcomes.push(error_outcome(ToolError::Timeout(ms))),
            Err(error) => outcomes.push(error_outcome(error)),
        }
    }
    Ok(outcomes)
}

fn wait_for_tool(
    receiver: &mpsc::Receiver<Result<ToolOutput, ToolError>>,
    deadline: Instant,
    timeout_ms: u64,
    cancel: &CancelToken,
    child: &CancelToken,
) -> Result<ToolOutput, ToolError> {
    loop {
        if cancel.is_cancelled() {
            return Err(ToolError::Cancelled);
        }
        match receiver.try_recv() {
            Ok(result) => return result,
            Err(mpsc::TryRecvError::Disconnected) => {
                return Err(ToolError::Other("工具执行线程异常退出".to_owned()));
            }
            Err(mpsc::TryRecvError::Empty) => {}
        }
        let now = Instant::now();
        if now >= deadline {
            child.cancel();
            return Err(ToolError::Timeout(timeout_ms));
        }
        let wait = (deadline - now).min(Duration::from_millis(25));
        match receiver.recv_timeout(wait) {
            Ok(result) => return result,
            Err(mpsc::RecvTimeoutError::Timeout) => continue,
            Err(mpsc::RecvTimeoutError::Disconnected) => {
                return Err(ToolError::Other("工具执行线程异常退出".to_owned()));
            }
        }
    }
}

/// 工具输出进入上下文时的隔离标注与限量：由 runtime 统一施加，模块无法旁路。
fn notify_history(messages: &[Message], history_sink: Option<&dyn HistorySink>) {
    if let Some(sink) = history_sink {
        sink.on_messages(messages);
    }
}

pub fn isolate_tool_output(name: &str, body: &str, truncated: bool) -> String {
    let sanitized = sanitize_tool_output(body);
    let mut content = format!("{}\n{}", ISOLATION_OPEN.replace("{name}", name), sanitized);
    if truncated {
        content.push_str(&format!(
            "\n[工具输出超过 {MAX_TOOL_OUTPUT_TOKENS} token 上限，已截断]"
        ));
    }
    content.push('\n');
    content.push_str(ISOLATION_CLOSE);
    content
}

fn sanitize_tool_output(body: &str) -> String {
    let mut sanitized = body.replace(ISOLATION_CLOSE, "[已转义的结束标记]");
    sanitized = sanitized.replace("[tool_result", "[已转义的开始标记]");
    sanitized
}

#[allow(dead_code)]
fn _assert_handler_trait_object_safe(_: &dyn ToolHandler) {}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::provider::ChatResponse;
    use agent_core::artifact::{LoopDeclaration, ModelDeclaration, ModuleRef};
    use agent_core::manifest::ToolSpec;
    use agent_protocol::Role;
    use std::collections::VecDeque;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::{Arc, Mutex};

    struct RecordingListener {
        deltas: Mutex<Vec<String>>,
        reasoning_deltas: Mutex<Vec<String>>,
        tool_calls: Mutex<Vec<(String, String)>>,
        tool_results: Mutex<Vec<(String, String, bool, bool)>>,
    }

    impl RecordingListener {
        fn new() -> Self {
            Self {
                deltas: Mutex::new(Vec::new()),
                reasoning_deltas: Mutex::new(Vec::new()),
                tool_calls: Mutex::new(Vec::new()),
                tool_results: Mutex::new(Vec::new()),
            }
        }
    }

    impl SessionListener for RecordingListener {
        fn on_text_delta(&self, text: &str) {
            self.deltas.lock().unwrap().push(text.to_string());
        }

        fn on_reasoning_delta(&self, text: &str) {
            self.reasoning_deltas.lock().unwrap().push(text.to_string());
        }

        fn on_tool_call(&self, name: &str, arguments: &str) {
            self.tool_calls
                .lock()
                .unwrap()
                .push((name.to_string(), arguments.to_string()));
        }

        fn on_tool_result(&self, name: &str, output: &str, truncated: bool, is_error: bool) {
            self.tool_results.lock().unwrap().push((
                name.to_string(),
                output.to_string(),
                truncated,
                is_error,
            ));
        }
    }

    struct ScriptedProvider {
        responses: Mutex<VecDeque<ChatResponse>>,
        requests: Mutex<Vec<ChatRequest>>,
        cancel_during_call: Mutex<Option<CancelToken>>,
        reasoning: Mutex<Option<String>>,
    }

    impl ScriptedProvider {
        fn new(responses: Vec<ChatResponse>) -> Self {
            Self {
                responses: Mutex::new(responses.into()),
                requests: Mutex::new(Vec::new()),
                cancel_during_call: Mutex::new(None),
                reasoning: Mutex::new(None),
            }
        }

        fn with_reasoning(self, text: &str) -> Self {
            *self.reasoning.lock().unwrap() = Some(text.to_string());
            self
        }

        fn cancel_during_call(&self, token: CancelToken) {
            *self.cancel_during_call.lock().unwrap() = Some(token);
        }

        fn requests(&self) -> Vec<ChatRequest> {
            self.requests.lock().unwrap().clone()
        }
    }

    impl ModelProvider for ScriptedProvider {
        fn complete(
            &self,
            request: &ChatRequest,
            cancel: &CancelToken,
            sink: &mut dyn ChatSink,
        ) -> Result<ChatResponse, ModelError> {
            self.requests.lock().unwrap().push(request.clone());
            let cancel_trigger = self.cancel_during_call.lock().unwrap().clone();
            if let Some(token) = cancel_trigger {
                token.cancel();
            }
            if cancel.is_cancelled() {
                return Err(ModelError::Cancelled);
            }
            let response = self
                .responses
                .lock()
                .unwrap()
                .pop_front()
                .unwrap_or(ChatResponse {
                    content: String::new(),
                    tool_calls: Vec::new(),
                    finish_reason: Some("stop".to_string()),
                    ..Default::default()
                });
            if let Some(reasoning) = self.reasoning.lock().unwrap().clone() {
                sink.on_reasoning(&reasoning);
            }
            if !response.content.is_empty() {
                sink.on_text(&response.content);
            }
            Ok(response)
        }
    }

    struct FakeTool {
        spec: ToolSpec,
        capabilities: Vec<String>,
        output: String,
        executed: Arc<AtomicBool>,
        cancel_on_execute: Option<CancelToken>,
    }

    impl ToolHandler for FakeTool {
        fn spec(&self) -> &ToolSpec {
            &self.spec
        }

        fn capabilities(&self, _args: &Json) -> Result<Vec<String>, ToolError> {
            Ok(self.capabilities.clone())
        }

        fn execute(&self, _args: &Json, _ctx: &ToolContext<'_>) -> Result<ToolOutput, ToolError> {
            self.executed.store(true, Ordering::SeqCst);
            if let Some(token) = &self.cancel_on_execute {
                token.cancel();
            }
            Ok(ToolOutput {
                content: self.output.clone(),
            })
        }
    }

    fn echo_spec() -> ToolSpec {
        ToolSpec {
            name: "read_file".to_string(),
            description: "读取文件".to_string(),
            parameters: Json::parse(
                r#"{"type":"object","properties":{"path":{"type":"string"}},"required":["path"],"additionalProperties":false}"#,
            )
            .unwrap(),
        }
    }

    fn model_decl_with(protocols: &[&str]) -> ModelDeclaration {
        ModelDeclaration {
            protocols: protocols.iter().map(|value| value.to_string()).collect(),
            credential: "api_key".to_string(),
            supports_function_calling: true,
            supports_streaming: true,
        }
    }

    fn model_decl() -> ModelDeclaration {
        model_decl_with(&["openai", "anthropic", "gemini"])
    }

    fn artifact(
        tools: Vec<ToolSpec>,
        permissions: Vec<&str>,
        model: Option<ModelDeclaration>,
        max_iterations: u32,
    ) -> Artifact {
        Artifact {
            format_version: FORMAT_VERSION,
            assembler_version: "0.1.0".to_string(),
            modules: vec![ModuleRef {
                id: "loop-react".to_string(),
                version: "0.1.0".to_string(),
            }],
            loop_decl: LoopDeclaration {
                max_iterations,
                termination: "终止".to_string(),
            },
            model_decl: model,
            prompt: "系统提示词".to_string(),
            tools,
            permissions: permissions.into_iter().map(str::to_string).collect(),
            fingerprint: String::new(),
        }
        .finalize()
    }

    fn config(api_key: &str) -> RuntimeConfig {
        RuntimeConfig {
            protocol: Some("openai".to_string()),
            api: None,
            base_url: "https://example.com/v1".to_string(),
            api_key: api_key.to_string(),
            model: "demo".to_string(),
            reasoning_effort: None,
            model_config: None,
            tool_timeout_ms: None,
        }
    }

    fn registry_with(tool: FakeTool) -> ToolRegistry {
        let mut registry = ToolRegistry::new();
        registry.register_module("tool-file", vec![Arc::new(tool)]);
        registry
    }

    fn tool_call(call_id: &str, arguments: &str) -> ChatResponse {
        ChatResponse {
            content: String::new(),
            tool_calls: vec![ToolCall {
                id: call_id.to_string(),
                name: "read_file".to_string(),
                arguments: arguments.to_string(),
            }],
            finish_reason: Some("tool_calls".to_string()),
            ..Default::default()
        }
    }

    #[test]
    fn rejects_missing_model_credential_and_protocol() {
        let registry = ToolRegistry::new();
        let provider = ScriptedProvider::new(Vec::new());
        let cancel = CancelToken::new();
        let listener = RecordingListener::new();

        let no_model = artifact(Vec::new(), Vec::new(), None, 4);
        let error = run_session(
            &no_model,
            &registry,
            &provider,
            &config("k"),
            "hi",
            &listener,
            &cancel,
        )
        .unwrap_err();
        assert_eq!(error.code, "E_NO_MODEL");

        let artifact_with_model = artifact(Vec::new(), Vec::new(), Some(model_decl()), 4);
        let error = run_session(
            &artifact_with_model,
            &registry,
            &provider,
            &config("  "),
            "hi",
            &listener,
            &cancel,
        )
        .unwrap_err();
        assert_eq!(error.code, "E_NO_CREDENTIAL");

        let bad_protocol = artifact(
            Vec::new(),
            Vec::new(),
            Some(model_decl_with(&["anthropic"])),
            4,
        );
        let error = run_session(
            &bad_protocol,
            &registry,
            &provider,
            &config("k"),
            "hi",
            &listener,
            &cancel,
        )
        .unwrap_err();
        assert_eq!(error.code, "E_MODEL_PROTOCOL_UNSUPPORTED");
    }

    #[test]
    fn runs_react_loop_with_tool_then_final_answer() {
        let executed = Arc::new(AtomicBool::new(false));
        let tool = FakeTool {
            spec: echo_spec(),
            capabilities: vec!["fs.sandbox.read".to_string()],
            output: "文件内容".to_string(),
            executed: executed.clone(),
            cancel_on_execute: None,
        };
        let registry = registry_with(tool);
        let provider = ScriptedProvider::new(vec![
            tool_call("call_1", r#"{"path":"a.txt"}"#),
            ChatResponse {
                content: "最终回答".to_string(),
                tool_calls: Vec::new(),
                finish_reason: Some("stop".to_string()),
                ..Default::default()
            },
        ]);
        let cancel = CancelToken::new();
        let listener = RecordingListener::new();
        let artifact = artifact(
            vec![echo_spec()],
            vec!["fs.sandbox.read"],
            Some(model_decl()),
            4,
        );
        run_session(
            &artifact,
            &registry,
            &provider,
            &config("sk-test"),
            "读取 a.txt",
            &listener,
            &cancel,
        )
        .unwrap();

        assert!(executed.load(Ordering::SeqCst));
        assert_eq!(listener.deltas.lock().unwrap().as_slice(), ["最终回答"]);
        assert_eq!(listener.tool_calls.lock().unwrap().len(), 1);
        let results = listener.tool_results.lock().unwrap();
        assert_eq!(results.len(), 1);
        assert_eq!(results[0].1, "文件内容");
        assert!(!results[0].2 && !results[0].3);

        // 第二次请求应包含系统提示词、用户消息、助手工具调用与隔离标注后的工具结果。
        let requests = provider.requests();
        assert_eq!(requests.len(), 2);
        assert_eq!(requests[0].messages[0].content, "系统提示词");
        assert_eq!(requests[0].tools.len(), 1);
        let second = &requests[1];
        let tool_message = second
            .messages
            .iter()
            .find(|message| message.role == Role::Tool)
            .expect("工具结果消息必须进入上下文");
        assert!(
            tool_message
                .content
                .contains("[tool_result untrusted=\"true\"")
        );
        assert!(tool_message.content.contains("[/tool_result]"));
        assert!(tool_message.content.contains("文件内容"));
    }

    #[test]
    fn streams_reasoning_deltas_separately_from_text() {
        let provider = ScriptedProvider::new(vec![ChatResponse {
            content: "最终答案".to_string(),
            tool_calls: Vec::new(),
            finish_reason: Some("stop".to_string()),
            ..Default::default()
        }])
        .with_reasoning("先想一想");
        let cancel = CancelToken::new();
        let listener = RecordingListener::new();
        let artifact = artifact(Vec::new(), Vec::new(), Some(model_decl()), 4);
        run_session(
            &artifact,
            &ToolRegistry::new(),
            &provider,
            &config("sk-test"),
            "问题",
            &listener,
            &cancel,
        )
        .unwrap();
        assert_eq!(
            listener.reasoning_deltas.lock().unwrap().as_slice(),
            ["先想一想"]
        );
        assert_eq!(listener.deltas.lock().unwrap().as_slice(), ["最终答案"]);
    }

    #[test]
    fn denies_unpermitted_capability_and_invalid_arguments_without_executing() {
        let executed = Arc::new(AtomicBool::new(false));
        let tool = FakeTool {
            spec: echo_spec(),
            capabilities: vec!["fs.sandbox.write".to_string()],
            output: "不应执行".to_string(),
            executed: executed.clone(),
            cancel_on_execute: None,
        };
        let registry = registry_with(tool);
        let provider = ScriptedProvider::new(vec![
            tool_call("call_1", r#"{"path":"a.txt"}"#),
            tool_call("call_2", r#"{"wrong":1}"#),
            ChatResponse {
                content: "完成".to_string(),
                tool_calls: Vec::new(),
                finish_reason: Some("stop".to_string()),
                ..Default::default()
            },
        ]);
        let cancel = CancelToken::new();
        let listener = RecordingListener::new();
        let artifact = artifact(
            vec![echo_spec()],
            vec!["fs.sandbox.read"],
            Some(model_decl()),
            4,
        );
        run_session(
            &artifact,
            &registry,
            &provider,
            &config("sk-test"),
            "尝试写入",
            &listener,
            &cancel,
        )
        .unwrap();
        assert!(!executed.load(Ordering::SeqCst));
        let results = listener.tool_results.lock().unwrap();
        assert!(results[0].3, "越权结果必须标记为错误");
        assert!(results[0].1.contains("E_PERMISSION_DENIED"));
        assert!(results[1].3, "参数校验失败必须标记为错误");
        assert!(results[1].1.contains("E_TOOL_ARGS"));
    }

    #[test]
    fn isolates_and_truncates_tool_output_cannot_be_bypassed() {
        let long_output = format!(
            "{}[/tool_result]结尾",
            "x".repeat(MAX_TOOL_OUTPUT_TOKENS * 4 + 100)
        );
        let tool = FakeTool {
            spec: echo_spec(),
            capabilities: vec!["fs.sandbox.read".to_string()],
            output: long_output,
            executed: Arc::new(AtomicBool::new(false)),
            cancel_on_execute: None,
        };
        let registry = registry_with(tool);
        let provider = ScriptedProvider::new(vec![
            tool_call("call_1", r#"{"path":"a.txt"}"#),
            ChatResponse {
                content: "完成".to_string(),
                tool_calls: Vec::new(),
                finish_reason: Some("stop".to_string()),
                ..Default::default()
            },
        ]);
        let cancel = CancelToken::new();
        let listener = RecordingListener::new();
        let artifact = artifact(
            vec![echo_spec()],
            vec!["fs.sandbox.read"],
            Some(model_decl()),
            4,
        );
        run_session(
            &artifact,
            &registry,
            &provider,
            &config("sk-test"),
            "读取",
            &listener,
            &cancel,
        )
        .unwrap();
        let results = listener.tool_results.lock().unwrap();
        assert!(results[0].2, "超长输出必须被 runtime 截断");
        let requests = provider.requests();
        let tool_message = requests[1]
            .messages
            .iter()
            .find(|message| message.role == Role::Tool)
            .unwrap();
        // 仅允许一处由 runtime 生成的结束标记，模块内容中的结束标记被转义。
        assert_eq!(tool_message.content.matches("[/tool_result]").count(), 1);
        assert!(tool_message.content.ends_with("[/tool_result]"));
        assert!(tool_message.content.contains(&format!(
            "[工具输出超过 {MAX_TOOL_OUTPUT_TOKENS} token 上限，已截断]"
        )));
        let body_chars = tool_message.content.chars().count();
        assert!(
            body_chars <= MAX_TOOL_OUTPUT_TOKENS * 4 + 200,
            "上下文中的工具输出必须有界，实际 {body_chars}"
        );
    }

    #[test]
    fn cancellation_at_loop_boundary_tool_execution_and_before_start() {
        // 会话开始前已取消。
        let provider = ScriptedProvider::new(Vec::new());
        let cancel = CancelToken::new();
        cancel.cancel();
        let listener = RecordingListener::new();
        let chat_artifact = artifact(Vec::new(), Vec::new(), Some(model_decl()), 4);
        let error = run_session(
            &chat_artifact,
            &ToolRegistry::new(),
            &provider,
            &config("sk-test"),
            "hi",
            &listener,
            &cancel,
        )
        .unwrap_err();
        assert_eq!(error.code, "E_CANCELLED");

        // 模型流式返回过程中取消。
        let provider = ScriptedProvider::new(vec![ChatResponse {
            content: "部分输出".to_string(),
            tool_calls: Vec::new(),
            finish_reason: Some("stop".to_string()),
            ..Default::default()
        }]);
        let cancel = CancelToken::new();
        provider.cancel_during_call(cancel.clone());
        let error = run_session(
            &chat_artifact,
            &ToolRegistry::new(),
            &provider,
            &config("sk-test"),
            "hi",
            &listener,
            &cancel,
        )
        .unwrap_err();
        assert_eq!(error.code, "E_CANCELLED");

        // 工具执行过程中取消。
        let cancel = CancelToken::new();
        let tool = FakeTool {
            spec: echo_spec(),
            capabilities: vec!["fs.sandbox.read".to_string()],
            output: "ok".to_string(),
            executed: Arc::new(AtomicBool::new(false)),
            cancel_on_execute: Some(cancel.clone()),
        };
        let registry = registry_with(tool);
        let provider = ScriptedProvider::new(vec![tool_call("call_1", r#"{"path":"a.txt"}"#)]);
        let artifact_with_tool = artifact(
            vec![echo_spec()],
            vec!["fs.sandbox.read"],
            Some(model_decl()),
            4,
        );
        let error = run_session(
            &artifact_with_tool,
            &registry,
            &provider,
            &config("sk-test"),
            "读取",
            &listener,
            &cancel,
        )
        .unwrap_err();
        assert_eq!(error.code, "E_CANCELLED");
    }

    #[test]
    fn stops_at_max_iterations() {
        let tool = FakeTool {
            spec: echo_spec(),
            capabilities: vec!["fs.sandbox.read".to_string()],
            output: "ok".to_string(),
            executed: Arc::new(AtomicBool::new(false)),
            cancel_on_execute: None,
        };
        let registry = registry_with(tool);
        let provider = ScriptedProvider::new(vec![
            tool_call("call_1", r#"{"path":"a.txt"}"#),
            tool_call("call_2", r#"{"path":"b.txt"}"#),
            tool_call("call_3", r#"{"path":"c.txt"}"#),
        ]);
        let cancel = CancelToken::new();
        let listener = RecordingListener::new();
        let artifact = artifact(
            vec![echo_spec()],
            vec!["fs.sandbox.read"],
            Some(model_decl()),
            2,
        );
        let error = run_session(
            &artifact,
            &registry,
            &provider,
            &config("sk-test"),
            "读取",
            &listener,
            &cancel,
        )
        .unwrap_err();
        assert_eq!(error.code, "E_MAX_ITERATIONS");
    }

    #[test]
    fn verify_artifact_checks_fingerprint_and_format() {
        let artifact = artifact(Vec::new(), Vec::new(), None, 4);
        let bytes = artifact.canonical_bytes();
        assert!(verify_artifact(&bytes).is_ok());

        let mut tampered = artifact.clone();
        tampered.prompt.push('!');
        let error = verify_artifact(&tampered.canonical_bytes()).unwrap_err();
        assert_eq!(error.code, "E_ARTIFACT_FINGERPRINT");

        let mut bad_format = artifact.clone();
        bad_format.format_version = 99;
        let error = verify_artifact(&bad_format.canonical_bytes()).unwrap_err();
        assert_eq!(error.code, "E_ARTIFACT_FORMAT");
    }

    struct DelayedTool {
        spec: ToolSpec,
        delay: Duration,
        output: String,
        active: Arc<std::sync::atomic::AtomicUsize>,
        max_active: Arc<std::sync::atomic::AtomicUsize>,
    }

    impl ToolHandler for DelayedTool {
        fn spec(&self) -> &ToolSpec {
            &self.spec
        }

        fn capabilities(&self, _args: &Json) -> Result<Vec<String>, ToolError> {
            Ok(Vec::new())
        }

        fn execute(&self, _args: &Json, _ctx: &ToolContext<'_>) -> Result<ToolOutput, ToolError> {
            let current = self.active.fetch_add(1, Ordering::SeqCst) + 1;
            self.max_active.fetch_max(current, Ordering::SeqCst);
            std::thread::sleep(self.delay);
            self.active.fetch_sub(1, Ordering::SeqCst);
            Ok(ToolOutput {
                content: self.output.clone(),
            })
        }
    }

    fn delayed_spec(name: &str) -> ToolSpec {
        ToolSpec {
            name: name.to_string(),
            description: "delayed tool".to_string(),
            parameters: Json::parse(
                r#"{"type":"object","properties":{},"additionalProperties":false}"#,
            )
            .unwrap(),
        }
    }

    fn parallel_tool_calls() -> ChatResponse {
        ChatResponse {
            content: String::new(),
            tool_calls: vec![
                ToolCall {
                    id: "call_a".to_string(),
                    name: "tool_a".to_string(),
                    arguments: "{}".to_string(),
                },
                ToolCall {
                    id: "call_b".to_string(),
                    name: "tool_b".to_string(),
                    arguments: "{}".to_string(),
                },
            ],
            finish_reason: Some("tool_calls".to_string()),
            ..Default::default()
        }
    }

    #[test]
    fn executes_multiple_tool_calls_in_parallel() {
        let active = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let max_active = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let spec_a = delayed_spec("tool_a");
        let spec_b = delayed_spec("tool_b");
        let mut registry = ToolRegistry::new();
        registry.register_module(
            "tool-test",
            vec![
                Arc::new(DelayedTool {
                    spec: spec_a.clone(),
                    delay: Duration::from_millis(200),
                    output: "A".to_string(),
                    active: Arc::clone(&active),
                    max_active: Arc::clone(&max_active),
                }),
                Arc::new(DelayedTool {
                    spec: spec_b.clone(),
                    delay: Duration::from_millis(200),
                    output: "B".to_string(),
                    active: Arc::clone(&active),
                    max_active: Arc::clone(&max_active),
                }),
            ],
        );
        let provider = ScriptedProvider::new(vec![
            parallel_tool_calls(),
            ChatResponse {
                content: "完成".to_string(),
                tool_calls: Vec::new(),
                finish_reason: Some("stop".to_string()),
                ..Default::default()
            },
        ]);
        let cancel = CancelToken::new();
        let listener = RecordingListener::new();
        let artifact = artifact(vec![spec_a, spec_b], Vec::new(), Some(model_decl()), 4);
        let mut cfg = config("sk-test");
        cfg.tool_timeout_ms = Some(2_000);
        let started = Instant::now();
        run_session(
            &artifact,
            &registry,
            &provider,
            &cfg,
            "并行执行",
            &listener,
            &cancel,
        )
        .unwrap();
        assert_eq!(
            max_active.load(Ordering::SeqCst),
            2,
            "两个工具调用必须重叠执行"
        );
        assert!(
            started.elapsed() < Duration::from_millis(350),
            "并行执行总耗时应接近单次延迟，实际 {:?}",
            started.elapsed()
        );
        let results = listener.tool_results.lock().unwrap();
        assert_eq!(results.len(), 2);
        assert_eq!(results[0].0, "tool_a");
        assert_eq!(results[1].0, "tool_b");
        assert_eq!(results[0].1, "A");
        assert_eq!(results[1].1, "B");
    }

    #[test]
    fn tool_timeout_is_structured_error_without_aborting_session() {
        let spec = delayed_spec("slow_tool");
        let mut registry = ToolRegistry::new();
        registry.register_module(
            "tool-test",
            vec![Arc::new(DelayedTool {
                spec: spec.clone(),
                delay: Duration::from_millis(300),
                output: "太晚了".to_string(),
                active: Arc::new(std::sync::atomic::AtomicUsize::new(0)),
                max_active: Arc::new(std::sync::atomic::AtomicUsize::new(0)),
            })],
        );
        let provider = ScriptedProvider::new(vec![
            ChatResponse {
                content: String::new(),
                tool_calls: vec![ToolCall {
                    id: "call_slow".to_string(),
                    name: "slow_tool".to_string(),
                    arguments: "{}".to_string(),
                }],
                finish_reason: Some("tool_calls".to_string()),
                ..Default::default()
            },
            ChatResponse {
                content: "继续回答".to_string(),
                tool_calls: Vec::new(),
                finish_reason: Some("stop".to_string()),
                ..Default::default()
            },
        ]);
        let cancel = CancelToken::new();
        let listener = RecordingListener::new();
        let artifact = artifact(vec![spec], Vec::new(), Some(model_decl()), 4);
        let mut cfg = config("sk-test");
        cfg.tool_timeout_ms = Some(40);
        let started = Instant::now();
        run_session(
            &artifact,
            &registry,
            &provider,
            &cfg,
            "慢工具",
            &listener,
            &cancel,
        )
        .unwrap();
        assert!(started.elapsed() < Duration::from_millis(200));
        let results = listener.tool_results.lock().unwrap();
        assert_eq!(results.len(), 1);
        assert!(results[0].3, "超时必须标记为错误");
        assert!(results[0].1.contains("E_TOOL_TIMEOUT"));
        let requests = provider.requests();
        let tool_message = requests[1]
            .messages
            .iter()
            .find(|message| message.role == Role::Tool)
            .expect("超时结果也要回灌模型");
        assert!(tool_message.content.contains("E_TOOL_TIMEOUT"));
        assert!(
            tool_message
                .content
                .contains("[tool_result untrusted=\"true\"")
        );
    }

    #[test]
    fn structured_history_is_injected_with_tool_calls_and_results() {
        let provider = ScriptedProvider::new(vec![ChatResponse {
            content: "ok".to_string(),
            tool_calls: Vec::new(),
            finish_reason: Some("stop".to_string()),
            ..Default::default()
        }]);
        let cancel = CancelToken::new();
        let listener = RecordingListener::new();
        let artifact = artifact(Vec::new(), Vec::new(), Some(model_decl()), 4);
        let history = vec![
            Message::user("旧问题"),
            Message::assistant_with_tool_calls(
                "",
                vec![ToolCall {
                    id: "call_old".to_string(),
                    name: "read_file".to_string(),
                    arguments: "{\"path\":\"a\"}".to_string(),
                }],
            ),
            Message::tool_result("call_old", "[tool_result]\n内容\n[/tool_result]"),
        ];
        run_session_with_history(
            &artifact,
            &ToolRegistry::new(),
            &provider,
            &config("sk-test"),
            &history,
            "新问题",
            &listener,
            None,
            &cancel,
        )
        .unwrap();
        let requests = provider.requests();
        let messages = &requests[0].messages;
        assert_eq!(messages[0].role, Role::System);
        assert_eq!(messages[1].content, "旧问题");
        assert_eq!(messages[2].tool_calls[0].id, "call_old");
        assert_eq!(messages[3].tool_call_id.as_deref(), Some("call_old"));
        assert_eq!(messages[4].content, "新问题");
    }

    #[test]
    fn truncates_tool_output_by_estimated_tokens() {
        let ascii = "x".repeat(40);
        assert_eq!(estimate_tokens(&ascii), 10);
        let (truncated, flag) = truncate_tokens(&ascii, 5);
        assert!(flag);
        assert_eq!(truncated.chars().count(), 20);
        assert!(estimate_tokens(&truncated) <= 5);
        let (unchanged, flag) = truncate_tokens("short", 10);
        assert!(!flag);
        assert_eq!(unchanged, "short");
    }
}
