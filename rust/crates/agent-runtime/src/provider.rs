//! 模型供应商适配器：用通用传输层 + 协议层实现多协议流式对话。
//!
//! 语义与重试策略对齐 `codex/codex-rs`：
//! - 请求级 / 流级重试共享总额度，指数退避（base 200ms）+ 0.9~1.1 jitter，服务端
//!   `Retry-After` 优先（支持数字秒与 HTTP-date）；
//! - 全链路可取消（建连、等待响应头、流读取、退避等待都能被取消令牌立即打断）；
//! - 分段超时（连接 / 等待响应头 / 流空闲），不限制长流总时长；
//! - 流提前结束（EOF）视为流错误而不是成功；`length/max_tokens` → `ResponseIncomplete`
//!   （保留 usage），`content_filter/safety/refusal` → `ContentFilter`；
//! - HTTP 错误体与流内错误按 code 表分类（`context_length_exceeded`、`server_is_overloaded`、
//!   `slow_down`、`insufficient_quota` 等），并保留服务端 `Retry-After`。

use agent_core::{CancelToken, ToolSpec};
use agent_models::{
    CustomModel, is_model_tool_capable, prepare_chat_completions_body, resolve_max_output_tokens,
    resolve_model_temperature,
};
use agent_protocol::error::{AudioInputErrorKind, UNKNOWN_INPUT_FILE};
use agent_protocol::{Message, ProviderError, ProviderProtocol, RetryPolicy, TokenUsage, ToolCall};
use agent_protocols::openai::chat::ChatUsage;
use agent_protocols::openai::{OpenAiApi, chat, responses};
use agent_protocols::reasoning::{self, ReasoningProvider};
use agent_protocols::{ProtocolError, claude, gemini};
use agent_transport::{
    EventStream, HttpClient, HttpConfig, SseEvent, StreamTransport, TransportError,
    parse_retry_after_ms,
};
use futures_util::StreamExt;
use serde_json::Value;
use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::Duration;

pub use agent_protocol::ProviderError as ModelError;

/// 一次模型调用的入参：对话历史与可用工具（工具规格来自装配产物）。
#[derive(Debug, Clone)]
pub struct ChatRequest<'a> {
    pub messages: &'a [Message],
    pub tools: &'a [ToolSpec],
    /// 用户选择的思考强度（档位值来自 [`agent_protocols::reasoning::ReasoningEffortTable`]）；为空表示不指定。
    pub reasoning_effort: Option<&'a str>,
}

/// 供应商返回的补全结果。
#[derive(Debug, Clone, Default)]
pub struct ChatResponse {
    pub content: String,
    pub tool_calls: Vec<ToolCall>,
    pub finish_reason: Option<String>,
    /// 供应商返回的 token 用量（未返回时为空）。
    pub usage: Option<TokenUsage>,
    /// 本次模型调用期间发生的重试次数（请求级 + 流级）。
    pub retries: u32,
}

/// 重试策略，默认值对齐 codex `ModelProviderInfo`：
/// `request_max_retries = 4`、`stream_max_retries = 5`、退避基数 200ms。
#[derive(Debug, Clone)]
pub struct RetryConfig {
    /// 请求级上限。两层共享总额度 max(request_max_retries, stream_max_retries)。
    pub request_max_retries: u32,
    /// 只用于已建流且未输出时的流错误，不能接管耗尽的请求重试。
    pub stream_max_retries: u32,
    /// 指数退避基数（毫秒）。
    pub base_delay_ms: u64,
}

impl Default for RetryConfig {
    fn default() -> Self {
        Self {
            request_max_retries: 4,
            stream_max_retries: 5,
            base_delay_ms: 200,
        }
    }
}

/// 流式回调：正文与思考内容分开推，解析规则由各协议自己负责。
///
/// 回调在调用 `complete` 的线程上同步触发，实现方不要做阻塞操作。
pub trait ChatSink {
    /// 一段新增的正文。
    fn on_text(&mut self, text: &str);

    /// 一段新增的思考内容；不关心推理过程时可以不实现。
    fn on_reasoning(&mut self, _text: &str) {}

    /// 发生一次重试（`attempt` 从 1 开始，`layer` 为 `request` / `stream`）。
    fn on_retry(&mut self, _attempt: u32, _delay_ms: u64, _layer: &str) {}
}

/// 端口：任何可完成一次对话的实现。
pub trait ModelProvider: Send + Sync {
    fn complete(
        &self,
        request: &ChatRequest<'_>,
        cancel: &CancelToken,
        sink: &mut dyn ChatSink,
    ) -> Result<ChatResponse, ProviderError>;

    /// Identifies the service that validated an uploaded recording.
    fn audio_scope(&self) -> Option<String> {
        None
    }
}

enum ProviderExecutor {
    /// 独立使用时自建 runtime。
    Owned(tokio::runtime::Runtime),
    /// 共享 runtime（FFI 组合根持有，调用发生在 blocking 线程上）。
    Shared(tokio::runtime::Handle),
}

/// 基于 agent-transport + agent-protocols 的默认实现，按协议分发到
/// OpenAI Chat Completions / OpenAI Responses / Anthropic Messages / Gemini。
pub struct HttpProvider {
    protocol: ProviderProtocol,
    /// OpenAI 协议使用的端点：Chat Completions（默认）或 Responses。
    openai_api: OpenAiApi,
    base_url: String,
    api_key: String,
    model: String,
    reasoning_provider: ReasoningProvider,
    /// 自定义模型能力配置（来自 `models.json`）；未配置时保持原有供应商默认行为。
    model_config: Option<CustomModel>,
    client: Arc<dyn StreamTransport>,
    retry: RetryConfig,
    executor: ProviderExecutor,
}

impl HttpProvider {
    /// 独立构造：自建 HTTP 客户端与单线程 runtime（供测试或非 FFI 场景使用）。
    pub fn new(
        protocol: Option<&str>,
        base_url: &str,
        api_key: &str,
        model: &str,
    ) -> Result<Self, ProviderError> {
        let client =
            HttpClient::with_config(HttpConfig::default()).map_err(classify_transport_error)?;
        let retry = RetryConfig::default();
        Self::with_owned_runtime(protocol, base_url, api_key, model, Arc::new(client), retry)
    }

    /// 共享构造：复用组合根持有的 `HttpClient`（连接池）与 `Runtime`，不在每次会话里重建。
    pub fn shared(
        protocol: Option<&str>,
        base_url: &str,
        api_key: &str,
        model: &str,
        client: HttpClient,
        retry: RetryConfig,
        handle: tokio::runtime::Handle,
    ) -> Result<Self, ProviderError> {
        Self::assemble(
            protocol,
            base_url,
            api_key,
            model,
            Arc::new(client),
            retry,
            ProviderExecutor::Shared(handle),
        )
    }

    fn with_owned_runtime(
        protocol: Option<&str>,
        base_url: &str,
        api_key: &str,
        model: &str,
        client: Arc<dyn StreamTransport>,
        retry: RetryConfig,
    ) -> Result<Self, ProviderError> {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .map_err(|error| {
                ProviderError::Transport(format!("failed to start async runtime: {error}"))
            })?;
        Self::assemble(
            protocol,
            base_url,
            api_key,
            model,
            client,
            retry,
            ProviderExecutor::Owned(runtime),
        )
    }

    fn assemble(
        protocol: Option<&str>,
        base_url: &str,
        api_key: &str,
        model: &str,
        client: Arc<dyn StreamTransport>,
        retry: RetryConfig,
        executor: ProviderExecutor,
    ) -> Result<Self, ProviderError> {
        let protocol_name = protocol
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .unwrap_or("openai");
        let protocol = ProviderProtocol::parse(protocol_name).ok_or_else(|| {
            ProviderError::Config(format!("unknown provider protocol: {protocol_name}"))
        })?;
        if api_key.trim().is_empty() {
            return Err(ProviderError::Config("api_key must not be empty".into()));
        }
        if model.trim().is_empty() {
            return Err(ProviderError::Config("model must not be empty".into()));
        }
        if !base_url.starts_with("http://") && !base_url.starts_with("https://") {
            return Err(ProviderError::Config(format!(
                "base_url must start with http(s)://, got {base_url}"
            )));
        }
        Ok(Self {
            protocol,
            openai_api: OpenAiApi::ChatCompletions,
            reasoning_provider: ReasoningProvider::detect(protocol, base_url, model),
            model_config: None,
            base_url: base_url.to_string(),
            api_key: api_key.to_string(),
            model: model.to_string(),
            client,
            retry,
            executor,
        })
    }

    /// 挂载自定义模型能力配置（`models.json` 条目）。
    pub fn with_model_config(mut self, model_config: Option<CustomModel>) -> Self {
        self.model_config = model_config;
        self
    }

    /// 选择 OpenAI 端点：`chat` / `chat-completions`（缺省）或 `responses`。
    /// 仅 `protocol == openai` 时生效；未知取值返回配置错误。
    pub fn with_openai_api(mut self, api: Option<&str>) -> Result<Self, ProviderError> {
        if self.protocol != ProviderProtocol::OpenAi {
            return Ok(self);
        }
        let Some(api) = api.map(str::trim).filter(|value| !value.is_empty()) else {
            return Ok(self);
        };
        let parsed = OpenAiApi::parse(&api.to_ascii_lowercase()).ok_or_else(|| {
            ProviderError::Config(format!(
                "unknown openai api: {api}（可选 chat-completions / responses）"
            ))
        })?;
        self.openai_api = parsed;
        Ok(self)
    }

    /// 工具调用能力：自定义模型 `supportsToolCall === false` 时不向模型发送工具定义。
    fn model_supports_tool_calls(&self) -> bool {
        self.model_config
            .as_ref()
            .map(is_model_tool_capable)
            .unwrap_or(true)
    }

    /// 最大输出 token：模型配置值 →（非自定义时）目录值 → 环境变量
    /// `CODEBUDDY_CODE_MAX_OUTPUT_TOKENS` 覆盖，超过 100000 截断；自定义模型未配置时省略。
    fn max_output_tokens(&self) -> Option<u32> {
        let is_custom = self.model_config.is_some();
        let resolved = resolve_max_output_tokens(self.model_config.as_ref(), None, is_custom);
        resolved
            .filter(|value| *value > 0)
            .and_then(|value| u32::try_from(value).ok())
    }

    /// 温度：自定义模型有值用配置值，缺省省略；未配置模型能力时保持不传。
    fn temperature(&self) -> Option<f32> {
        self.model_config
            .as_ref()
            .and_then(|model| resolve_model_temperature(model, true))
            .map(|value| value as f32)
    }

    /// 历史助手 `reasoning_content` 是否回传：DeepSeek 思考模式需要；模型显式声明
    /// `supportsReasoning` 不为 true 时不回传。
    fn include_assistant_reasoning(&self) -> bool {
        self.reasoning_provider == ReasoningProvider::DeepSeek
            && self
                .model_config
                .as_ref()
                .map(|model| model.supports_reasoning == Some(true))
                .unwrap_or(true)
    }

    /// 测试用：可注入自定义 HTTP 客户端与重试配置，自建 runtime。
    #[cfg(test)]
    fn for_test(
        protocol: Option<&str>,
        base_url: &str,
        api_key: &str,
        model: &str,
        client: HttpClient,
        retry: RetryConfig,
    ) -> Result<Self, ProviderError> {
        Self::with_owned_runtime(protocol, base_url, api_key, model, Arc::new(client), retry)
    }

    /// 测试用：注入任意 [`StreamTransport`] 实现（例如脚本化 mock）。
    #[cfg(test)]
    fn for_test_transport(
        protocol: Option<&str>,
        base_url: &str,
        api_key: &str,
        model: &str,
        client: Arc<dyn StreamTransport>,
        retry: RetryConfig,
    ) -> Result<Self, ProviderError> {
        Self::with_owned_runtime(protocol, base_url, api_key, model, client, retry)
    }

    /// 与 codex `retry_delay` 一致：Never → 不重试；ServerDirected → 仅服务端建议；
    /// Backoff → 服务端建议优先，否则 base * 2^(retry_number-1) * 0.9~1.1。
    fn retry_delay_for_error(&self, retry_number: u32, error: &ProviderError) -> Option<u64> {
        match error.retry_policy() {
            RetryPolicy::Never => None,
            RetryPolicy::ServerDirected => error.retry_after_ms(),
            RetryPolicy::Backoff => Some(
                error
                    .retry_after_ms()
                    .unwrap_or_else(|| backoff_delay_ms(self.retry.base_delay_ms, retry_number)),
            ),
        }
    }

    async fn sleep_cancelable(
        &self,
        delay_ms: u64,
        cancel: &CancelToken,
    ) -> Result<(), ProviderError> {
        if delay_ms == 0 {
            return if cancel.is_cancelled() {
                Err(ProviderError::Cancelled)
            } else {
                Ok(())
            };
        }
        tokio::select! {
            _ = cancel.cancelled() => Err(ProviderError::Cancelled),
            _ = tokio::time::sleep(Duration::from_millis(delay_ms)) => Ok(()),
        }
    }
}

impl ModelProvider for HttpProvider {
    fn audio_scope(&self) -> Option<String> {
        use sha2::{Digest, Sha256};
        use std::fmt::Write;
        if self.protocol != ProviderProtocol::OpenAi || self.openai_api != OpenAiApi::Responses {
            return None;
        }
        let mut hash = Sha256::new();
        hash.update(b"jasmine.responses.audio.v1\0");
        hash.update(responses::endpoint(&self.base_url).as_bytes());
        hash.update([0]);
        hash.update(self.api_key.as_bytes());
        let mut scope = String::with_capacity(64);
        for byte in hash.finalize() {
            write!(scope, "{byte:02x}").expect("writing to a string cannot fail");
        }
        Some(scope)
    }

    fn complete(
        &self,
        request: &ChatRequest<'_>,
        cancel: &CancelToken,
        sink: &mut dyn ChatSink,
    ) -> Result<ChatResponse, ProviderError> {
        let future = self.stream_async(request, cancel, sink);
        match &self.executor {
            ProviderExecutor::Owned(runtime) => runtime.block_on(future),
            ProviderExecutor::Shared(handle) => handle.block_on(future),
        }
    }
}

impl HttpProvider {
    async fn stream_async(
        &self,
        request: &ChatRequest<'_>,
        cancel: &CancelToken,
        sink: &mut dyn ChatSink,
    ) -> Result<ChatResponse, ProviderError> {
        match self.protocol {
            ProviderProtocol::OpenAi => match self.openai_api {
                OpenAiApi::ChatCompletions => self.openai_chat(request, cancel, sink).await,
                OpenAiApi::Responses => self.openai_responses(request, cancel, sink).await,
            },
            ProviderProtocol::Anthropic => self.claude(request, cancel, sink).await,
            ProviderProtocol::Gemini => self.gemini(request, cancel, sink).await,
        }
    }

    async fn stream_with_retry(
        &self,
        url: &str,
        headers: &[(&str, &str)],
        body: &Value,
        cancel: &CancelToken,
        sink: &mut dyn ChatSink,
    ) -> Result<ChatResponse, ProviderError> {
        // Bound handshakes and retry waits. Once streaming, the normal idle timer applies.
        let deadline = tokio::time::Instant::now() + Duration::from_secs(120);
        let max_retries = self
            .retry
            .request_max_retries
            .max(self.retry.stream_max_retries);
        let (mut requests, mut streams) = (0u32, 0u32);
        loop {
            let retries = requests + streams;
            let response = tokio::select! {
                biased;
                _ = cancel.cancelled() => return Err(ProviderError::Cancelled),
                _ = tokio::time::sleep_until(deadline) => return Err(ProviderError::Transport("模型请求重试时间已用完".into())),
                result = self.client.post_stream(url, headers, body) => result,
            };
            let mut emitted = false;
            let (error, layer, attempt, advice) = match response {
                Err(raw) => {
                    let retryable = raw.is_retryable();
                    let advice = raw.retry_after_ms();
                    let error = classify_transport_error(raw);
                    if !retryable || requests >= self.retry.request_max_retries {
                        return Err(error);
                    }
                    requests += 1;
                    (error, "request", requests, advice)
                }
                Ok(response) => {
                    let idle = self.client.stream_idle_timeout();
                    let events = response.events;
                    let result = match self.protocol {
                        ProviderProtocol::OpenAi => match self.openai_api {
                            OpenAiApi::ChatCompletions => {
                                consume_openai_chat(events, idle, cancel, sink, &mut emitted).await
                            }
                            OpenAiApi::Responses => {
                                consume_openai_responses(events, idle, cancel, sink, &mut emitted)
                                    .await
                            }
                        },
                        protocol => {
                            let (mapper, label): (fn(&SseEvent) -> PieceResult, _) =
                                if protocol == ProviderProtocol::Gemini {
                                    (gemini_piece, "gemini")
                                } else {
                                    (claude_piece, "claude")
                                };
                            consume_text_stream(events, idle, cancel, mapper, sink, &mut emitted)
                                .await
                                .and_then(|result| {
                                    validate_text_stream(&result, label)?;
                                    Ok(ChatResponse {
                                        content: result.text,
                                        tool_calls: result.tool_calls,
                                        finish_reason: result.stop_reason,
                                        usage: result.usage,
                                        retries,
                                    })
                                })
                        }
                    };
                    match result {
                        Ok(mut answer) => {
                            answer.retries = retries;
                            return Ok(answer);
                        }
                        Err(error)
                            if emitted
                                || error.token_usage().is_some()
                                || streams >= self.retry.stream_max_retries =>
                        {
                            return Err(error);
                        }
                        Err(error) => {
                            streams += 1;
                            (error, "stream", streams, None)
                        }
                    }
                }
            };
            if cancel.is_cancelled() {
                return Err(ProviderError::Cancelled);
            }
            if retries >= max_retries {
                return Err(error);
            }
            let Some(delay) = self.retry_delay_for_error(retries + 1, &error) else {
                return Err(error);
            };
            let delay = advice.unwrap_or(delay);
            if Duration::from_millis(delay)
                >= deadline.saturating_duration_since(tokio::time::Instant::now())
            {
                return Err(error);
            }
            sink.on_retry(attempt, delay, layer);
            self.sleep_cancelable(delay, cancel).await?;
        }
    }

    async fn openai_chat(
        &self,
        request: &ChatRequest<'_>,
        cancel: &CancelToken,
        sink: &mut dyn ChatSink,
    ) -> Result<ChatResponse, ProviderError> {
        let url = chat::endpoint(&self.base_url);
        let tools = if self.model_supports_tool_calls() {
            tool_definitions(request.tools)
        } else {
            Vec::new()
        };
        let mut body = chat::build_body_with_tools_and_reasoning(
            &self.model,
            request.messages,
            self.temperature(),
            self.max_output_tokens(),
            true,
            &tools,
            self.include_assistant_reasoning(),
        );
        reasoning::apply_reasoning_for_model(
            self.protocol,
            self.reasoning_provider,
            self.model_config.as_ref(),
            &mut body,
            request.reasoning_effort,
        );
        if let Some(model) = &self.model_config {
            prepare_chat_completions_body(&mut body, model, true, false);
        }
        let auth = format!("Bearer {}", self.api_key);
        let headers = [
            ("Authorization", auth.as_str()),
            ("content-type", "application/json"),
        ];

        self.stream_with_retry(&url, &headers, &body, cancel, sink)
            .await
    }

    /// OpenAI Responses API（`POST /responses`）：与 Chat 共享受控重试、取消与能力裁剪，
    /// 请求体、推理字段与流式事件解析走 [`agent_protocols::openai::responses`]。
    async fn openai_responses(
        &self,
        request: &ChatRequest<'_>,
        cancel: &CancelToken,
        sink: &mut dyn ChatSink,
    ) -> Result<ChatResponse, ProviderError> {
        let url = responses::endpoint(&self.base_url);
        let tools = if self.model_supports_tool_calls() {
            responses_tool_definitions(request.tools)
        } else {
            Vec::new()
        };
        let mut body = responses::build_body_with_tools(
            &self.model,
            request.messages,
            self.temperature(),
            self.max_output_tokens(),
            true,
            &tools,
        );
        reasoning::apply_reasoning_for_responses(
            self.reasoning_provider,
            self.model_config.as_ref(),
            &mut body,
            request.reasoning_effort,
        );
        let auth = format!("Bearer {}", self.api_key);
        let headers = [
            ("Authorization", auth.as_str()),
            ("content-type", "application/json"),
        ];

        self.stream_with_retry(&url, &headers, &body, cancel, sink)
            .await
    }

    async fn claude(
        &self,
        request: &ChatRequest<'_>,
        cancel: &CancelToken,
        sink: &mut dyn ChatSink,
    ) -> Result<ChatResponse, ProviderError> {
        let url = claude::endpoint(&self.base_url);
        let claude_tools = if self.model_supports_tool_calls() {
            claude_tool_definitions(request.tools)
        } else {
            Vec::new()
        };
        let mut body = claude::build_body_with_tools_and_reasoning(
            &self.model,
            request.messages,
            self.max_output_tokens(),
            self.temperature(),
            true,
            &claude_tools,
            self.include_assistant_reasoning(),
        );
        reasoning::apply_reasoning_for_model(
            self.protocol,
            self.reasoning_provider,
            self.model_config.as_ref(),
            &mut body,
            request.reasoning_effort,
        );
        let headers: Vec<(&str, &str)> = claude::HEADERS
            .iter()
            .copied()
            .chain(std::iter::once(("x-api-key", self.api_key.as_str())))
            .collect();

        self.stream_with_retry(&url, &headers, &body, cancel, sink)
            .await
    }

    async fn gemini(
        &self,
        request: &ChatRequest<'_>,
        cancel: &CancelToken,
        sink: &mut dyn ChatSink,
    ) -> Result<ChatResponse, ProviderError> {
        let url = gemini::endpoint(&self.base_url, &self.model, true);
        let gemini_tools = if self.model_supports_tool_calls() {
            gemini_tool_definitions(request.tools)
        } else {
            Vec::new()
        };
        let mut body = gemini::build_body_with_tools(
            request.messages,
            self.temperature(),
            self.max_output_tokens(),
            &gemini_tools,
        );
        reasoning::apply_reasoning_for_model(
            self.protocol,
            self.reasoning_provider,
            self.model_config.as_ref(),
            &mut body,
            request.reasoning_effort,
        );
        let headers = [
            ("x-goog-api-key", self.api_key.as_str()),
            ("content-type", "application/json"),
        ];

        self.stream_with_retry(&url, &headers, &body, cancel, sink)
            .await
    }
}

/// codex `backoff(attempt)`：200ms 起，每次翻倍；attempt=1 为 base，抖动 0.9~1.1。
fn backoff_delay_ms(base_ms: u64, retry_number: u32) -> u64 {
    let exponent = retry_number.saturating_sub(1).min(16);
    let base = base_ms.saturating_mul(1u64 << exponent);
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|duration| u64::from(duration.subsec_nanos()))
        .unwrap_or(0);
    let jitter_milli = 900 + (nanos % 201);
    ((u128::from(base) * u128::from(jitter_milli)) / 1000) as u64
}

fn tool_definitions(tools: &[ToolSpec]) -> Vec<chat::ToolDefinition> {
    tools
        .iter()
        .map(|tool| chat::ToolDefinition {
            name: tool.name.clone(),
            description: tool.description.clone(),
            parameters: tool_parameters_schema(tool),
        })
        .collect()
}

fn responses_tool_definitions(tools: &[ToolSpec]) -> Vec<responses::ToolDefinition> {
    tools
        .iter()
        .map(|tool| responses::ToolDefinition {
            name: tool.name.clone(),
            description: tool.description.clone(),
            parameters: tool_parameters_schema(tool),
        })
        .collect()
}

fn tool_parameters_schema(tool: &ToolSpec) -> Value {
    serde_json::from_str::<Value>(&tool.parameters.canonical_string()).unwrap_or(Value::Null)
}

fn claude_tool_definitions(tools: &[ToolSpec]) -> Vec<claude::ToolDefinition> {
    tools
        .iter()
        .map(|tool| claude::ToolDefinition {
            name: tool.name.clone(),
            description: tool.description.clone(),
            input_schema: tool_parameters_schema(tool),
        })
        .collect()
}

fn gemini_tool_definitions(tools: &[ToolSpec]) -> Vec<gemini::ToolDefinition> {
    tools
        .iter()
        .map(|tool| gemini::ToolDefinition {
            name: tool.name.clone(),
            description: tool.description.clone(),
            parameters: tool_parameters_schema(tool),
        })
        .collect()
}

fn usage_from_chat(usage: ChatUsage) -> TokenUsage {
    TokenUsage {
        prompt_tokens: u64::from(usage.prompt_tokens),
        completion_tokens: u64::from(usage.completion_tokens),
        cached_prompt_tokens: u64::from(usage.cached_prompt_tokens),
        cache_write_prompt_tokens: 0,
        reasoning_tokens: u64::from(usage.reasoning_tokens),
    }
}

fn usage_from_claude(usage: claude::ClaudeUsage) -> TokenUsage {
    TokenUsage {
        // Anthropic reports uncached input, cache hits and cache creation separately.
        prompt_tokens: u64::from(usage.input_tokens)
            + u64::from(usage.cache_read_input_tokens)
            + u64::from(usage.cache_creation_input_tokens),
        completion_tokens: u64::from(usage.output_tokens),
        cached_prompt_tokens: u64::from(usage.cache_read_input_tokens),
        cache_write_prompt_tokens: u64::from(usage.cache_creation_input_tokens),
        reasoning_tokens: 0,
    }
}

fn usage_from_gemini(usage: gemini::GeminiUsage) -> TokenUsage {
    TokenUsage {
        prompt_tokens: u64::from(usage.prompt_tokens),
        completion_tokens: u64::from(usage.completion_tokens),
        cached_prompt_tokens: u64::from(usage.cached_prompt_tokens),
        cache_write_prompt_tokens: 0,
        reasoning_tokens: u64::from(usage.reasoning_tokens),
    }
}

fn usage_from_responses(usage: responses::ResponseUsage) -> TokenUsage {
    TokenUsage {
        prompt_tokens: u64::from(usage.prompt_tokens),
        completion_tokens: u64::from(usage.completion_tokens),
        cached_prompt_tokens: u64::from(usage.cached_prompt_tokens),
        cache_write_prompt_tokens: 0,
        reasoning_tokens: u64::from(usage.reasoning_tokens),
    }
}

/// 流事件中的用量是累计值，按字段取最大值合并。
fn merge_usage_max(current: &mut Option<TokenUsage>, next: TokenUsage) {
    match current {
        None => *current = Some(next),
        Some(accumulated) => {
            accumulated.prompt_tokens = accumulated.prompt_tokens.max(next.prompt_tokens);
            accumulated.completion_tokens =
                accumulated.completion_tokens.max(next.completion_tokens);
            accumulated.cached_prompt_tokens = accumulated
                .cached_prompt_tokens
                .max(next.cached_prompt_tokens);
            accumulated.cache_write_prompt_tokens = accumulated
                .cache_write_prompt_tokens
                .max(next.cache_write_prompt_tokens);
            accumulated.reasoning_tokens = accumulated.reasoning_tokens.max(next.reasoning_tokens);
        }
    }
}

#[derive(Default)]
struct ToolSlot {
    id: String,
    name: String,
    arguments: String,
}

async fn consume_openai_chat(
    mut events: EventStream,
    idle_timeout: Duration,
    cancel: &CancelToken,
    sink: &mut dyn ChatSink,
    emitted: &mut bool,
) -> Result<ChatResponse, ProviderError> {
    let mut text = String::new();
    let mut slots: BTreeMap<u32, ToolSlot> = BTreeMap::new();
    let mut finish_reason: Option<String> = None;
    let mut usage: Option<TokenUsage> = None;

    loop {
        // 已经收到 finish_reason 后只再等一小段时间收取 trailing usage 分片，避免长连接空等。
        let wait = if finish_reason.is_some() {
            Duration::from_millis(2_000).min(idle_timeout)
        } else {
            idle_timeout
        };
        let next = tokio::select! {
            _ = cancel.cancelled() => return Err(ProviderError::Cancelled),
            result = tokio::time::timeout(wait, events.next()) => result,
        };
        let event = match next {
            Ok(Some(event)) => event.map_err(classify_transport_error)?,
            Ok(None) => break,
            Err(_) => {
                if finish_reason.is_some() {
                    break;
                }
                return Err(ProtocolError::Transport(TransportError::Timeout(format!(
                    "模型流超过 {}ms 没有新数据",
                    idle_timeout.as_millis()
                )))
                .into_provider_error());
            }
        };
        if event.data.trim() == "[DONE]" {
            break;
        }
        let Some(chunk) = chat::decode(&event).map_err(protocol_error)? else {
            continue;
        };
        if let Some(failure) = chunk.failure() {
            return Err(classify_stream_failure(
                failure.message,
                failure.kind.as_deref(),
                failure.code.as_deref(),
                failure.status,
                failure.headers.as_ref(),
            ));
        }
        if let Some(reasoning) = chunk.reasoning() {
            *emitted = true;
            sink.on_reasoning(reasoning);
        }
        if let Some(delta) = chunk.text() {
            *emitted = true;
            text.push_str(delta);
            sink.on_text(delta);
        }
        for delta in chunk.tool_calls() {
            let slot = slots.entry(delta.index).or_default();
            if let Some(id) = &delta.id {
                if !id.is_empty() {
                    slot.id = id.clone();
                }
            }
            if let Some(function) = &delta.function {
                if let Some(name) = &function.name {
                    slot.name.push_str(name);
                }
                if let Some(arguments) = &function.arguments {
                    slot.arguments.push_str(arguments);
                }
            }
        }
        if let Some(chunk_usage) = chunk.usage() {
            merge_usage_max(&mut usage, usage_from_chat(chunk_usage));
        }
        if let Some(reason) = chunk.finish_reason() {
            finish_reason = Some(reason.to_string());
        }
        if finish_reason.is_some() && usage.is_some() {
            break;
        }
    }

    let tool_calls: Vec<ToolCall> = slots
        .into_values()
        .filter(|slot| !slot.name.is_empty())
        .map(|slot| ToolCall {
            id: slot.id,
            name: slot.name,
            arguments: slot.arguments,
        })
        .collect();

    let Some(finish_reason_value) = finish_reason.as_deref() else {
        // 与 codex sse_stream 一致：流提前结束（没有 finish_reason）不是成功。
        return Err(ProviderError::Stream(
            "stream closed before completion".to_owned(),
        ));
    };
    if let Some(reason) = incomplete_reason(finish_reason_value) {
        if is_content_filter_reason(&reason) {
            return Err(ProviderError::ContentFilter);
        }
        return Err(ProviderError::ResponseIncomplete { reason, usage });
    }
    if text.is_empty() && tool_calls.is_empty() {
        return Err(ProviderError::Decode(
            "stream ended without any text".to_owned(),
        ));
    }
    Ok(ChatResponse {
        content: text,
        tool_calls,
        finish_reason,
        usage,
        retries: 0,
    })
}

/// Responses 流的终态：`response.completed` 或 `response.incomplete`。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ResponsesTerminal {
    Completed,
    Incomplete,
}

// 缺少 item.id 的兼容端点仍可能提供 output_index。不同位置的重复 call_id
// 必须分别保留给会话层校验，不能在聚合参数时被合并成一次有效调用。
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord)]
enum ResponseSlot {
    Item(String),
    Index(u32),
    Call(String),
    Unidentified(usize),
}

async fn consume_openai_responses(
    mut events: EventStream,
    idle_timeout: Duration,
    cancel: &CancelToken,
    sink: &mut dyn ChatSink,
    emitted: &mut bool,
) -> Result<ChatResponse, ProviderError> {
    let mut text = String::new();
    let mut slots: BTreeMap<ResponseSlot, ToolSlot> = BTreeMap::new();
    // Item ID identifies fragments. Only output_index or first appearance determines order.
    let mut order: Vec<(Option<u32>, ResponseSlot)> = Vec::new();
    let mut usage: Option<TokenUsage> = None;
    let mut terminal: Option<ResponsesTerminal> = None;
    let mut terminal_incomplete: Option<String> = None;
    let mut terminal_calls: Vec<ToolCall> = Vec::new();
    let mut terminal_text: Option<String> = None;
    let mut terminal_refusal: Option<String> = None;

    loop {
        let next = tokio::select! {
            _ = cancel.cancelled() => return Err(ProviderError::Cancelled),
            result = tokio::time::timeout(idle_timeout, events.next()) => result,
        };
        let event = match next {
            Ok(Some(event)) => event.map_err(classify_transport_error)?,
            Ok(None) => break,
            Err(_) => {
                if terminal.is_some() {
                    break;
                }
                return Err(ProtocolError::Transport(TransportError::Timeout(format!(
                    "模型流超过 {}ms 没有新数据",
                    idle_timeout.as_millis()
                )))
                .into_provider_error());
            }
        };
        if event.data.trim() == "[DONE]" {
            break;
        }
        let Some(piece) = responses::decode(&event).map_err(protocol_error)? else {
            continue;
        };
        if let Some(message) = piece.failure() {
            return Err(classify_stream_failure(
                message,
                None,
                piece.failure_code().as_deref(),
                None,
                None,
            ));
        }
        if let Some(reasoning) = piece.reasoning() {
            *emitted = true;
            sink.on_reasoning(reasoning);
        }
        if let Some(delta) = piece.text() {
            *emitted = true;
            text.push_str(delta);
            sink.on_text(delta);
        }
        if let Some(call) = piece.function_call_item() {
            let key = call
                .item_id
                .filter(|value| !value.is_empty())
                .map(ResponseSlot::Item)
                .or_else(|| piece.output_index().map(ResponseSlot::Index))
                .or_else(|| {
                    call.call_id
                        .clone()
                        .filter(|id| !id.is_empty())
                        .map(ResponseSlot::Call)
                })
                .unwrap_or(ResponseSlot::Unidentified(order.len()));
            if let Some((index, _)) = order.iter_mut().find(|(_, id)| id == &key) {
                *index = index.or(piece.output_index());
            } else {
                order.push((piece.output_index(), key.clone()));
            }
            let slot = slots.entry(key).or_default();
            if let Some(id) = call.call_id.filter(|value| !value.is_empty()) {
                slot.id = id;
            }
            if !call.name.is_empty() {
                slot.name = call.name;
            }
            if !call.arguments.is_empty() {
                slot.arguments = call.arguments;
            }
        }
        if let Some((item_id, delta)) = piece.function_call_arguments_delta() {
            let slot = slots
                .entry(ResponseSlot::Item(item_id.to_string()))
                .or_default();
            slot.arguments.push_str(delta);
        }
        if let Some((item_id, arguments)) = piece.function_call_arguments_done() {
            let slot = slots
                .entry(ResponseSlot::Item(item_id.to_string()))
                .or_default();
            slot.arguments = arguments.to_string();
        }
        if let Some(value) = piece.usage() {
            merge_usage_max(&mut usage, usage_from_responses(value));
        }
        if piece.is_completed() || piece.is_incomplete() {
            let calls = piece.terminal_function_calls();
            if !calls.is_empty() {
                terminal_calls = calls
                    .into_iter()
                    .filter(|call| !call.name.is_empty())
                    .map(|call| ToolCall {
                        id: call.call_id.unwrap_or_default(),
                        name: call.name,
                        arguments: call.arguments,
                    })
                    .collect();
            }
            if let Some(full_text) = piece.terminal_text() {
                if !full_text.is_empty() {
                    terminal_text = Some(full_text);
                }
            }
            if let Some(refusal) = piece.terminal_refusal() {
                terminal_refusal = Some(refusal);
            }
            if piece.is_completed() {
                terminal = Some(ResponsesTerminal::Completed);
            } else {
                terminal_incomplete = Some(
                    piece
                        .incomplete_reason()
                        .unwrap_or("incomplete")
                        .to_string(),
                );
                terminal = Some(ResponsesTerminal::Incomplete);
            }
            break;
        }
    }

    let Some(terminal) = terminal else {
        // 与 Chat 流一致：没有正常终止标记的 EOF 视为流错误，触发重连。
        return Err(ProviderError::Stream(
            "stream closed before completion".to_owned(),
        ));
    };
    if let Some(full_text) = terminal_text {
        if let Some(suffix) = full_text.strip_prefix(&text) {
            if !suffix.is_empty() {
                *emitted = true;
                sink.on_text(suffix);
                text = full_text;
            }
        } else if matches!(terminal, ResponsesTerminal::Completed) {
            return Err(ProviderError::Decode(
                "Responses 终态正文与已输出的增量不一致".into(),
            ));
        }
    }
    let tool_calls = if !terminal_calls.is_empty() {
        terminal_calls
    } else {
        if order.iter().all(|(index, _)| index.is_some()) {
            order.sort_by_key(|(index, _)| *index);
        }
        order
            .into_iter()
            .filter_map(|(_, id)| slots.remove(&id))
            .filter(|slot| !slot.name.is_empty())
            .map(|slot| ToolCall {
                id: slot.id,
                name: slot.name,
                arguments: slot.arguments,
            })
            .collect()
    };
    match terminal {
        ResponsesTerminal::Completed => {
            if text.is_empty() && tool_calls.is_empty() {
                if terminal_refusal.is_some() {
                    return Err(ProviderError::ContentFilter);
                }
                return Err(ProviderError::Decode(
                    "stream ended without any text".to_owned(),
                ));
            }
            Ok(ChatResponse {
                content: text,
                tool_calls,
                finish_reason: Some("stop".to_string()),
                usage,
                retries: 0,
            })
        }
        ResponsesTerminal::Incomplete => {
            let raw_reason = terminal_incomplete.unwrap_or_else(|| "incomplete".to_string());
            if let Some(classified) = incomplete_reason(&raw_reason) {
                if is_content_filter_reason(&classified) {
                    return Err(ProviderError::ContentFilter);
                }
                return Err(ProviderError::ResponseIncomplete {
                    reason: classified,
                    usage,
                });
            }
            Err(ProviderError::ResponseIncomplete {
                reason: raw_reason,
                usage,
            })
        }
    }
}

/// 结束原因是否代表“不完整但明确”的状态（token 上限或内容安全拦截）。
fn incomplete_reason(reason: &str) -> Option<String> {
    let lower = reason.to_ascii_lowercase();
    match lower.as_str() {
        "length" | "max_tokens" | "max_output_tokens" | "content_filter" | "refusal" | "safety"
        | "recitation" | "blocklist" | "prohibited_content" | "spii" => Some(lower),
        _ => None,
    }
}

fn is_content_filter_reason(reason: &str) -> bool {
    matches!(
        reason,
        "content_filter"
            | "refusal"
            | "safety"
            | "recitation"
            | "blocklist"
            | "prohibited_content"
            | "spii"
    )
}

struct Piece {
    text: Option<String>,
    reasoning: Option<String>,
    usage: Option<TokenUsage>,
    finished: bool,
    failure: Option<ProviderError>,
    stop_reason: Option<String>,
    tools: Vec<PieceTool>,
}

enum PieceTool {
    Start { id: String, name: String },
    Delta(String),
    Stop,
    Complete(ToolCall),
}

type PieceResult = Result<Option<Piece>, ProtocolError>;

fn claude_piece(event: &SseEvent) -> PieceResult {
    Ok(claude::decode(event)?.map(|event| {
        let failure = event.failure().map(|message| {
            classify_stream_failure(message, event.failure_kind(), None, None, None)
        });
        let mut tools = Vec::new();
        if let Some((id, name)) = event.tool_use_start() {
            tools.push(PieceTool::Start {
                id: id.to_owned(),
                name: name.to_owned(),
            });
        }
        if let Some(fragment) = event.tool_json_delta() {
            tools.push(PieceTool::Delta(fragment.to_owned()));
        }
        if event.is_block_stop() {
            tools.push(PieceTool::Stop);
        }
        Piece {
            text: event.text().map(str::to_owned),
            reasoning: event.reasoning().map(str::to_owned),
            usage: event.usage().map(usage_from_claude),
            finished: event.is_finished(),
            failure,
            stop_reason: event.stop_reason().map(str::to_owned),
            tools,
        }
    }))
}

fn gemini_piece(event: &SseEvent) -> PieceResult {
    Ok(gemini::decode(event)?.map(|event| {
        let failure = event.failure().map(|failure| {
            let status_code = failure.code.or(match failure.status.as_deref() {
                Some("RESOURCE_EXHAUSTED") => Some(429),
                Some("UNAVAILABLE") => Some(503),
                Some("INVALID_ARGUMENT") | Some("FAILED_PRECONDITION") => Some(400),
                Some("PERMISSION_DENIED") => Some(403),
                Some("NOT_FOUND") => Some(404),
                _ => None,
            });
            classify_provider_error_fields(
                status_code,
                failure.message,
                None,
                None,
                failure.status.as_deref(),
                None,
            )
            .unwrap_or_else(|| {
                ProviderError::Stream(
                    failure
                        .status
                        .unwrap_or_else(|| "gemini stream error".to_owned()),
                )
            })
        });
        let tools = event
            .function_calls()
            .into_iter()
            .map(|call| {
                PieceTool::Complete(ToolCall {
                    id: call.id.unwrap_or_default(),
                    name: call.name,
                    arguments: call.arguments,
                })
            })
            .collect();
        Piece {
            text: event.text(),
            reasoning: event.reasoning(),
            usage: event.usage().map(usage_from_gemini),
            finished: event.is_finished(),
            failure,
            stop_reason: event.finish_reason().map(str::to_owned),
            tools,
        }
    }))
}

struct TextStreamResult {
    text: String,
    usage: Option<TokenUsage>,
    stop_reason: Option<String>,
    tool_calls: Vec<ToolCall>,
}

fn validate_text_stream(result: &TextStreamResult, label: &str) -> Result<(), ProviderError> {
    if let Some(reason) = result.stop_reason.as_deref().and_then(incomplete_reason) {
        if is_content_filter_reason(&reason) {
            return Err(ProviderError::ContentFilter);
        }
        return Err(ProviderError::ResponseIncomplete {
            reason,
            usage: result.usage,
        });
    }
    if result.text.is_empty() && result.tool_calls.is_empty() {
        return Err(ProviderError::Decode(format!(
            "{label} stream ended without any text"
        )));
    }
    Ok(())
}

fn flush_current_tool(current: &mut Option<ToolSlot>, calls: &mut Vec<ToolCall>) {
    if let Some(slot) = current.take() {
        if !slot.name.is_empty() {
            calls.push(ToolCall {
                id: slot.id,
                name: slot.name,
                arguments: slot.arguments,
            });
        }
    }
}

async fn consume_text_stream(
    mut events: EventStream,
    idle_timeout: Duration,
    cancel: &CancelToken,
    map: impl Fn(&SseEvent) -> PieceResult,
    sink: &mut dyn ChatSink,
    emitted: &mut bool,
) -> Result<TextStreamResult, ProviderError> {
    let mut text = String::new();
    let mut usage: Option<TokenUsage> = None;
    let mut stop_reason: Option<String> = None;
    let mut tool_calls: Vec<ToolCall> = Vec::new();
    let mut current_tool: Option<ToolSlot> = None;
    let mut missing_gemini_ids = Vec::new();
    let mut finished = false;

    loop {
        let next = tokio::select! {
            _ = cancel.cancelled() => return Err(ProviderError::Cancelled),
            result = tokio::time::timeout(idle_timeout, events.next()) => result,
        };
        let event = match next {
            Ok(Some(event)) => event.map_err(classify_transport_error)?,
            Ok(None) => break,
            Err(_) => {
                if finished || stop_reason.is_some() {
                    break;
                }
                return Err(ProtocolError::Transport(TransportError::Timeout(format!(
                    "模型流超过 {}ms 没有新数据",
                    idle_timeout.as_millis()
                )))
                .into_provider_error());
            }
        };
        let Some(piece) = map(&event).map_err(protocol_error)? else {
            continue;
        };
        if let Some(failure) = piece.failure {
            return Err(failure);
        }
        if let Some(reasoning) = piece.reasoning {
            *emitted = true;
            sink.on_reasoning(&reasoning);
        }
        if let Some(delta) = piece.text {
            *emitted = true;
            text.push_str(&delta);
            sink.on_text(&delta);
        }
        for tool in piece.tools {
            match tool {
                PieceTool::Start { id, name } => {
                    flush_current_tool(&mut current_tool, &mut tool_calls);
                    current_tool = Some(ToolSlot {
                        id,
                        name,
                        arguments: String::new(),
                    });
                }
                PieceTool::Delta(fragment) => {
                    if let Some(slot) = current_tool.as_mut() {
                        slot.arguments.push_str(&fragment);
                    }
                }
                PieceTool::Stop => {
                    flush_current_tool(&mut current_tool, &mut tool_calls);
                }
                PieceTool::Complete(call) => {
                    if call.id.is_empty() {
                        missing_gemini_ids.push(tool_calls.len());
                    }
                    tool_calls.push(call);
                }
            }
        }
        if let Some(piece_usage) = piece.usage {
            merge_usage_max(&mut usage, piece_usage);
        }
        if let Some(reason) = piece.stop_reason {
            stop_reason = Some(reason);
        }
        if piece.finished {
            finished = true;
            break;
        }
    }

    flush_current_tool(&mut current_tool, &mut tool_calls);
    if !finished {
        // 与 codex sse_stream 一致：没有正常结束标记的 EOF 视为流错误，触发重连。
        return Err(ProviderError::Stream(
            "stream closed before completion".to_owned(),
        ));
    }
    // Gemini permits omitted IDs. Reserve all explicit IDs, including those in later events.
    if !missing_gemini_ids.is_empty() {
        let mut used: std::collections::HashSet<_> =
            tool_calls.iter().map(|c| c.id.clone()).collect();
        let mut next = 0;
        for index in missing_gemini_ids {
            loop {
                let id = format!("call_{next}");
                next += 1;
                if used.insert(id.clone()) {
                    tool_calls[index].id = id;
                    break;
                }
            }
        }
    }
    Ok(TextStreamResult {
        text,
        usage,
        stop_reason,
        tool_calls,
    })
}

trait ProtocolErrorExt {
    fn into_provider_error(self) -> ProviderError;
}

impl ProtocolErrorExt for ProtocolError {
    fn into_provider_error(self) -> ProviderError {
        protocol_error(self)
    }
}

fn classify_transport_error(error: TransportError) -> ProviderError {
    match error {
        TransportError::Status {
            status,
            body,
            retry_after_ms,
        } => classify_http_error(status, &body, retry_after_ms),
        TransportError::Network(error) => ProviderError::Transport(error.to_string()),
        TransportError::Timeout(message) => {
            ProviderError::Transport(format!("请求超时：{message}"))
        }
        TransportError::Sse(message) => ProviderError::Decode(message),
    }
}

/// 对齐 codex `api_bridge::map_api_error`：HTTP 错误体先按 provider error JSON 分类，
/// 无法识别时再回退到状态码语义。
fn classify_http_error(status: u16, body: &str, retry_after_ms: Option<u64>) -> ProviderError {
    if status == 404
        && (body.trim() == UNKNOWN_INPUT_FILE
            || serde_json::from_str::<Value>(body)
                .ok()
                .is_some_and(|response| {
                    response.pointer("/error/message").and_then(Value::as_str)
                        == Some(UNKNOWN_INPUT_FILE)
                }))
    {
        return ProviderError::Http {
            status,
            body: UNKNOWN_INPUT_FILE.into(),
        };
    }
    if let Some(error) = parse_provider_error_body(status, body, retry_after_ms) {
        return error;
    }
    match status {
        429 => ProviderError::RateLimitExceeded {
            message: body.to_owned(),
            retry_after_ms,
        },
        value if (400..500).contains(&value) => {
            ProviderError::InvalidRequest(format!("HTTP {value}：{body}"))
        }
        value => ProviderError::Http {
            status: value,
            body: body.to_owned(),
        },
    }
}

fn parse_provider_error_body(
    status: u16,
    body: &str,
    retry_after_ms: Option<u64>,
) -> Option<ProviderError> {
    let value: Value = serde_json::from_str(body).ok()?;
    let error = value.get("error").unwrap_or(&value);
    let message = error
        .get("message")
        .and_then(Value::as_str)
        .or_else(|| error.as_str())
        .unwrap_or(body)
        .to_owned();
    let code = error.get("code").and_then(Value::as_str);
    let kind = error.get("type").and_then(Value::as_str);
    let status_text = error.get("status").and_then(Value::as_str);
    classify_provider_error_fields(
        Some(status),
        message,
        kind,
        code,
        status_text,
        retry_after_ms,
    )
}

/// 与 codex `parse_terminal_provider_error` / `responses_error` 对应的 code 表分类。
/// HTTP 错误体与三家流内 error 事件共用。
fn classify_provider_error_fields(
    status: Option<u16>,
    message: String,
    kind: Option<&str>,
    code: Option<&str>,
    status_text: Option<&str>,
    retry_after_ms: Option<u64>,
) -> Option<ProviderError> {
    if matches!(status, None | Some(400)) {
        if let Some(kind) = code.and_then(|code| audio_input_error_kind(code, &message)) {
            return Some(ProviderError::InvalidAudioInput { kind, message });
        }
    }
    let code_lower = code.unwrap_or_default().to_ascii_lowercase();
    let kind_lower = kind.unwrap_or_default().to_ascii_lowercase();
    let status_lower = status_text.unwrap_or_default().to_ascii_lowercase();

    let quota_exhausted = |value: &str| {
        matches!(
            value,
            "insufficient_quota" | "credit_balance_exhausted" | "organization_usage_limit_exceeded"
        )
    };
    if quota_exhausted(&code_lower) || quota_exhausted(&kind_lower) {
        return Some(ProviderError::QuotaExceeded(message));
    }
    // Claude 与 Gemini 通常只给通用的参数错误类型。仅识别明确的输入超限消息，
    // 避免将配额、输出上限或其他 400 错误当成上下文不足而额外发起摘要请求。
    let context_code =
        |value: &str| matches!(value, "context_length_exceeded" | "context_window_exceeded");
    if context_code(&code_lower)
        || context_code(&kind_lower)
        || ((kind_lower == "invalid_request_error"
            || status_lower == "invalid_argument"
            || status == Some(400))
            && {
                let text = message.to_ascii_lowercase();
                text.starts_with("prompt is too long:")
                    || text.contains("input token count")
                        && text.contains("exceeds the maximum number of tokens allowed")
                    || text.contains("maximum context length is") && text.contains("tokens")
            })
    {
        return Some(ProviderError::ContextWindowExceeded(message));
    }
    match code_lower.as_str() {
        "content_policy_violation" => {
            return Some(ProviderError::ContentPolicyViolation(message));
        }
        "invalid_prompt" | "model_not_found" => {
            return Some(ProviderError::InvalidRequest(message));
        }
        "server_is_overloaded" | "policy_capacity_unavailable" => {
            return Some(ProviderError::ServerOverloaded {
                message,
                retry_after_ms,
            });
        }
        _ => {}
    }

    if code_lower == "slow_down"
        || code_lower.contains("rate_limit")
        || kind_lower.contains("rate_limit")
        || status_lower == "resource_exhausted"
        || status == Some(429)
    {
        let advice = retry_after_ms.or_else(|| parse_retry_delay_from_message(&message));
        return Some(ProviderError::RateLimitExceeded {
            message,
            retry_after_ms: advice,
        });
    }
    if kind_lower.contains("overloaded")
        || status_lower == "unavailable"
        || matches!(status, Some(529))
    {
        return Some(ProviderError::ServerOverloaded {
            message,
            retry_after_ms,
        });
    }
    if kind_lower.contains("invalid_request")
        || kind_lower.contains("authentication")
        || kind_lower.contains("permission")
        || status_lower == "invalid_argument"
        || status_lower == "failed_precondition"
    {
        return Some(ProviderError::InvalidRequest(message));
    }
    None
}

// Responses uses audio_too_large for both a single recording and a combined
// limit. An ambiguous error must never authorize dropping a recording.
fn audio_input_error_kind(code: &str, message: &str) -> Option<AudioInputErrorKind> {
    use AudioInputErrorKind::*;
    match code {
        "audio_too_short"
        | "invalid_audio"
        | "invalid_audio_data"
        | "invalid_audio_format"
        | "missing_audio_sample_rate" => return Some(Recording),
        "audio_too_large" => {}
        _ => return None,
    }
    let positive = |s: &str| s.parse::<f64>().ok().filter(|n| n.is_finite() && *n > 0.0);
    let message = message.trim();
    Some(match message {
        "The combined audio input is too large." => CombinedTooLarge,
        "The audio input is too long." => RecordingTooLong,
        "The audio input is too large." => Recording,
        _ if message
            .strip_prefix("Audio duration ")
            .and_then(|s| s.strip_suffix('.'))
            .and_then(|s| s.split_once(" exceeds maximum duration of "))
            .and_then(|(duration, limit)| positive(duration).zip(positive(limit)))
            .is_some_and(|(duration, limit)| duration > limit) =>
        {
            RecordingTooLong
        }
        _ if message
            .strip_prefix("Audio must be less than ")
            .and_then(|s| s.strip_suffix(" MB in size."))
            .and_then(positive)
            .is_some() =>
        {
            Recording
        }
        _ => UnknownSizeLimit,
    })
}

/// 对齐 codex `responses_error::try_parse_retry_delay`：仅从限流消息里解析
/// `try again in <num> (s|ms|second|seconds)`。
fn parse_retry_delay_from_message(message: &str) -> Option<u64> {
    let lower = message.to_ascii_lowercase();
    let marker = "try again in";
    let start = lower.find(marker)? + marker.len();
    let rest = lower[start..].trim_start();
    let digits: String = rest
        .chars()
        .take_while(|ch| ch.is_ascii_digit() || *ch == '.')
        .collect();
    let value: f64 = digits.parse().ok()?;
    if !value.is_finite() || value < 0.0 {
        return None;
    }
    let unit = rest[digits.len()..].trim_start();
    if unit.starts_with("ms") {
        Some(value as u64)
    } else if unit.starts_with('s') || unit.starts_with("second") {
        Some((value * 1000.0) as u64)
    } else {
        None
    }
}

fn classify_stream_failure(
    message: String,
    kind: Option<&str>,
    code: Option<&str>,
    status: Option<u16>,
    headers: Option<&BTreeMap<String, String>>,
) -> ProviderError {
    let retry_after_ms = headers.and_then(|map| {
        map.iter()
            .find(|(key, _)| key.eq_ignore_ascii_case("retry-after"))
            .and_then(|(_, value)| parse_retry_after_ms(value))
    });
    classify_provider_error_fields(status, message.clone(), kind, code, None, retry_after_ms)
        .unwrap_or(ProviderError::Stream(message))
}

fn protocol_error(error: ProtocolError) -> ProviderError {
    match error {
        ProtocolError::Transport(error) => classify_transport_error(error),
        ProtocolError::Decode(message) => ProviderError::Decode(message),
        ProtocolError::Api(message) => ProviderError::Stream(message),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use agent_protocol::{Message, TokenUsage};
    use serde_json::json;
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::{Arc, Mutex};

    #[derive(Default)]
    struct RecordingSink {
        text: String,
        reasoning: String,
        retries: Vec<(u32, u64, String)>,
    }

    impl ChatSink for RecordingSink {
        fn on_text(&mut self, text: &str) {
            self.text.push_str(text);
        }

        fn on_reasoning(&mut self, text: &str) {
            self.reasoning.push_str(text);
        }

        fn on_retry(&mut self, attempt: u32, delay_ms: u64, layer: &str) {
            self.retries.push((attempt, delay_ms, layer.to_owned()));
        }
    }

    enum Step {
        Sse(String),
        Status {
            code: u16,
            retry_after: Option<&'static str>,
            body: &'static str,
        },
        /// 返回 200 响应头后挂起，不发任何数据块，直到客户端断开或超时。
        HangHeaders,
    }

    struct TestServer {
        base_url: String,
        calls: Arc<AtomicUsize>,
    }

    fn spawn_server(script: Vec<Step>) -> TestServer {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let calls = Arc::new(AtomicUsize::new(0));
        let bodies = Arc::new(Mutex::new(Vec::new()));
        let calls_for_server = Arc::clone(&calls);
        let bodies_for_server = Arc::clone(&bodies);
        std::thread::spawn(move || {
            for step in script {
                let (mut stream, _) = listener.accept().unwrap();
                calls_for_server.fetch_add(1, Ordering::SeqCst);
                let body = read_request_body(&mut stream);
                bodies_for_server.lock().unwrap().push(body);
                match step {
                    Step::Sse(data) => {
                        let response = format!(
                            "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nConnection: close\r\n\r\n{data}"
                        );
                        let _ = stream.write_all(response.as_bytes());
                        let _ = stream.flush();
                    }
                    Step::Status {
                        code,
                        retry_after,
                        body,
                    } => {
                        let mut headers = format!(
                            "HTTP/1.1 {code} ERROR\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n",
                            body.len()
                        );
                        if let Some(value) = retry_after {
                            headers.push_str(&format!("Retry-After: {value}\r\n"));
                        }
                        headers.push_str("\r\n");
                        let _ = stream.write_all(headers.as_bytes());
                        let _ = stream.write_all(body.as_bytes());
                        let _ = stream.flush();
                    }
                    Step::HangHeaders => {
                        let headers = "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nConnection: close\r\n\r\n";
                        let _ = stream.write_all(headers.as_bytes());
                        let _ = stream.flush();
                        let mut buffer = [0u8; 64];
                        let _ = stream.set_read_timeout(Some(Duration::from_millis(300)));
                        let _ = stream.read(&mut buffer);
                    }
                }
            }
        });
        TestServer {
            base_url: format!("http://127.0.0.1:{port}"),
            calls,
        }
    }

    fn read_request_body(stream: &mut std::net::TcpStream) -> String {
        let mut buffer = Vec::new();
        let mut chunk = [0u8; 4096];
        let header_end;
        loop {
            let count = stream.read(&mut chunk).unwrap();
            if count == 0 {
                return String::new();
            }
            buffer.extend_from_slice(&chunk[..count]);
            if let Some(position) = buffer.windows(4).position(|window| window == b"\r\n\r\n") {
                header_end = position + 4;
                break;
            }
        }
        let headers = String::from_utf8_lossy(&buffer[..header_end]).to_string();
        let content_length = headers
            .lines()
            .find_map(|line| {
                let lower = line.to_ascii_lowercase();
                lower
                    .strip_prefix("content-length:")
                    .and_then(|value| value.trim().parse::<usize>().ok())
            })
            .unwrap_or(0);
        while buffer.len() < header_end + content_length {
            let count = stream.read(&mut chunk).unwrap();
            if count == 0 {
                break;
            }
            buffer.extend_from_slice(&chunk[..count]);
        }
        String::from_utf8_lossy(&buffer[header_end..]).to_string()
    }

    fn fast_retry() -> RetryConfig {
        RetryConfig {
            request_max_retries: 2,
            stream_max_retries: 2,
            base_delay_ms: 1,
        }
    }

    fn request<'a>() -> ChatRequest<'a> {
        static MESSAGES: std::sync::LazyLock<[Message; 1]> =
            std::sync::LazyLock::new(|| [Message::user("hi")]);
        ChatRequest {
            messages: &*MESSAGES,
            tools: &[],
            reasoning_effort: None,
        }
    }

    fn openai_sse(text: &str, finish: &str, usage: Option<(&str, &str)>) -> String {
        let mut sse = format!(
            "data: {{\"choices\":[{{\"delta\":{{\"content\":\"{text}\"}}}}]}}\n\n\
             data: {{\"choices\":[{{\"delta\":{{}},\"finish_reason\":\"{finish}\"}}]}}\n\n"
        );
        if let Some((prompt, completion)) = usage {
            sse.push_str(&format!(
                "data: {{\"choices\":[],\"usage\":{{\"prompt_tokens\":{prompt},\"completion_tokens\":{completion},\"prompt_tokens_details\":{{\"cached_tokens\":3}},\"completion_tokens_details\":{{\"reasoning_tokens\":4}}}}}}\n\n"
            ));
        }
        sse.push_str("data: [DONE]\n\n");
        sse
    }

    #[test]
    fn retries_request_on_server_error_then_succeeds_with_usage() {
        let server = spawn_server(vec![
            Step::Status {
                code: 503,
                retry_after: None,
                body: "busy",
            },
            Step::Sse(openai_sse("你好", "stop", Some(("12", "7")))),
        ]);
        let client = HttpClient::with_config(HttpConfig::default()).unwrap();
        let provider = HttpProvider::for_test(
            Some("openai"),
            &server.base_url,
            "sk-test",
            "demo",
            client,
            fast_retry(),
        )
        .unwrap();
        let cancel = CancelToken::new();
        let mut sink = RecordingSink::default();
        let response = provider
            .complete(&request(), &cancel, &mut sink)
            .expect("第二次请求应成功");
        assert_eq!(response.content, "你好");
        assert_eq!(sink.text, "你好");
        assert_eq!(response.finish_reason.as_deref(), Some("stop"));
        assert_eq!(
            response.usage,
            Some(TokenUsage {
                prompt_tokens: 12,
                completion_tokens: 7,
                cached_prompt_tokens: 3,
                cache_write_prompt_tokens: 0,
                reasoning_tokens: 4,
            })
        );
        assert_eq!(response.retries, 1);
        assert_eq!(sink.retries.len(), 1);
        assert_eq!(sink.retries[0].2, "request");
        assert_eq!(server.calls.load(Ordering::SeqCst), 2);
    }

    #[test]
    fn rate_limit_after_exhausted_retries_carries_retry_after() {
        let server = spawn_server(vec![
            Step::Status {
                code: 429,
                retry_after: Some("0"),
                body: "{\"error\":{\"message\":\"slow down\",\"type\":\"rate_limit_error\",\"code\":\"rate_limit_exceeded\"}}",
            },
            Step::Status {
                code: 429,
                retry_after: Some("1"),
                body: "{\"error\":{\"message\":\"slow down\",\"type\":\"rate_limit_error\",\"code\":\"rate_limit_exceeded\"}}",
            },
            Step::Status {
                code: 429,
                retry_after: Some("1"),
                body: "{\"error\":{\"message\":\"slow down\",\"type\":\"rate_limit_error\",\"code\":\"rate_limit_exceeded\"}}",
            },
        ]);
        let client = HttpClient::with_config(HttpConfig::default()).unwrap();
        let provider = HttpProvider::for_test(
            Some("openai"),
            &server.base_url,
            "sk-test",
            "demo",
            client,
            RetryConfig {
                request_max_retries: 2,
                stream_max_retries: 0,
                base_delay_ms: 1,
            },
        )
        .unwrap();
        let cancel = CancelToken::new();
        let mut sink = RecordingSink::default();
        let error = provider
            .complete(&request(), &cancel, &mut sink)
            .unwrap_err();
        assert!(matches!(error, ProviderError::RateLimitExceeded { .. }));
        assert_eq!(
            error.retry_after_ms(),
            Some(1000),
            "错误应保留服务端建议的等待时长（不截断）"
        );
        assert_eq!(server.calls.load(Ordering::SeqCst), 3);
        assert_eq!(sink.retries.len(), 2);
    }

    #[test]
    fn claude_and_gemini_report_input_limits_as_invalid_arguments() {
        for body in [
            r#"{"error":{"type":"invalid_request_error","message":"prompt is too long: 200010 tokens > 200000 maximum"}}"#,
            r#"{"error":{"status":"INVALID_ARGUMENT","message":"The input token count (10001) exceeds the maximum number of tokens allowed (10000)."}} "#,
        ] {
            assert!(matches!(
                classify_http_error(400, body, None),
                ProviderError::ContextWindowExceeded(_)
            ));
        }
        assert!(matches!(
            classify_http_error(
                400,
                r#"{"error":{"type":"invalid_request_error","message":"max_tokens is too large"}}"#,
                None
            ),
            ProviderError::InvalidRequest(_)
        ));
    }

    #[test]
    fn http_context_window_error_body_is_classified() {
        let server = spawn_server(vec![Step::Status {
            code: 400,
            retry_after: None,
            body: "{\"error\":{\"message\":\"This model's maximum context length is 8192 tokens\",\"type\":\"invalid_request_error\",\"code\":\"context_length_exceeded\"}}",
        }]);
        let client = HttpClient::with_config(HttpConfig::default()).unwrap();
        let provider = HttpProvider::for_test(
            Some("openai"),
            &server.base_url,
            "sk-test",
            "demo",
            client,
            RetryConfig {
                request_max_retries: 0,
                stream_max_retries: 0,
                base_delay_ms: 1,
            },
        )
        .unwrap();
        let cancel = CancelToken::new();
        let mut sink = RecordingSink::default();
        let error = provider
            .complete(&request(), &cancel, &mut sink)
            .unwrap_err();
        assert!(matches!(error, ProviderError::ContextWindowExceeded(_)));
    }

    #[test]
    fn openai_length_finish_reason_is_incomplete_and_keeps_usage() {
        let server = spawn_server(vec![Step::Sse(openai_sse(
            "部分内容",
            "length",
            Some(("10", "5")),
        ))]);
        let client = HttpClient::with_config(HttpConfig::default()).unwrap();
        let provider = HttpProvider::for_test(
            Some("openai"),
            &server.base_url,
            "sk-test",
            "demo",
            client,
            RetryConfig {
                request_max_retries: 0,
                stream_max_retries: 0,
                base_delay_ms: 1,
            },
        )
        .unwrap();
        let cancel = CancelToken::new();
        let mut sink = RecordingSink::default();
        let error = provider
            .complete(&request(), &cancel, &mut sink)
            .unwrap_err();
        match error {
            ProviderError::ResponseIncomplete { reason, usage } => {
                assert_eq!(reason, "length");
                assert_eq!(
                    usage,
                    Some(TokenUsage {
                        prompt_tokens: 10,
                        completion_tokens: 5,
                        cached_prompt_tokens: 3,
                        cache_write_prompt_tokens: 0,
                        reasoning_tokens: 4,
                    })
                );
            }
            other => panic!("期望 ResponseIncomplete，实际 {other:?}"),
        }
        assert_eq!(sink.text, "部分内容", "已流出的内容仍应到达 sink");
    }

    #[test]
    fn openai_content_filter_is_distinct_from_incomplete() {
        let server = spawn_server(vec![Step::Sse(openai_sse("", "content_filter", None))]);
        let client = HttpClient::with_config(HttpConfig::default()).unwrap();
        let provider = HttpProvider::for_test(
            Some("openai"),
            &server.base_url,
            "sk-test",
            "demo",
            client,
            RetryConfig {
                request_max_retries: 0,
                stream_max_retries: 0,
                base_delay_ms: 1,
            },
        )
        .unwrap();
        let cancel = CancelToken::new();
        let mut sink = RecordingSink::default();
        let error = provider
            .complete(&request(), &cancel, &mut sink)
            .unwrap_err();
        assert!(matches!(error, ProviderError::ContentFilter));
    }

    #[test]
    fn premature_eof_is_a_stream_error() {
        let partial = "data: {\"choices\":[{\"delta\":{\"content\":\"半截\"}}]}\n\n".to_string();
        let server = spawn_server(vec![Step::Sse(partial)]);
        let client = HttpClient::with_config(HttpConfig::default()).unwrap();
        let provider = HttpProvider::for_test(
            Some("openai"),
            &server.base_url,
            "sk-test",
            "demo",
            client,
            RetryConfig {
                request_max_retries: 0,
                stream_max_retries: 0,
                base_delay_ms: 1,
            },
        )
        .unwrap();
        let cancel = CancelToken::new();
        let mut sink = RecordingSink::default();
        let error = provider
            .complete(&request(), &cancel, &mut sink)
            .unwrap_err();
        assert!(matches!(error, ProviderError::Stream(_)));
        assert_eq!(sink.text, "半截");
    }

    #[test]
    fn sse_rate_limit_error_retried_with_plaintext_delay() {
        let error_sse = "data: {\"error\":{\"message\":\"rate limit reached, try again in 1ms\",\"type\":\"rate_limit_error\",\"code\":\"rate_limit_exceeded\"}}\n\n";
        let server = spawn_server(vec![
            Step::Sse(error_sse.to_string()),
            Step::Sse(openai_sse("恢复", "stop", None)),
        ]);
        let client = HttpClient::with_config(HttpConfig::default()).unwrap();
        let provider = HttpProvider::for_test(
            Some("openai"),
            &server.base_url,
            "sk-test",
            "demo",
            client,
            fast_retry(),
        )
        .unwrap();
        let cancel = CancelToken::new();
        let mut sink = RecordingSink::default();
        let response = provider
            .complete(&request(), &cancel, &mut sink)
            .expect("限流错误在未输出前应触发流级重试");
        assert_eq!(response.content, "恢复");
        assert_eq!(response.retries, 1);
        assert_eq!(sink.retries[0].1, 1, "应使用消息里的 try again in 1ms");
        assert_eq!(sink.retries[0].2, "stream");
    }

    #[test]
    fn stream_idle_timeout_is_retried_before_output() {
        let config = HttpConfig {
            connect_timeout: Duration::from_secs(2),
            request_timeout: Duration::from_secs(2),
            stream_idle_timeout: Duration::from_millis(150),
        };
        let client = HttpClient::with_config(config).unwrap();
        let server = spawn_server(vec![
            Step::HangHeaders,
            Step::Sse(openai_sse("ok", "stop", None)),
        ]);
        let provider = HttpProvider::for_test(
            Some("openai"),
            &server.base_url,
            "sk-test",
            "demo",
            client,
            fast_retry(),
        )
        .unwrap();
        let cancel = CancelToken::new();
        let mut sink = RecordingSink::default();
        let response = provider
            .complete(&request(), &cancel, &mut sink)
            .expect("流空闲超时后应重连");
        assert_eq!(response.content, "ok");
        assert_eq!(response.retries, 1);
    }

    #[test]
    fn cancel_interrupts_in_flight_stream_quickly() {
        let config = HttpConfig {
            connect_timeout: Duration::from_secs(2),
            request_timeout: Duration::from_secs(5),
            stream_idle_timeout: Duration::from_secs(5),
        };
        let client = HttpClient::with_config(config).unwrap();
        let server = spawn_server(vec![Step::HangHeaders]);
        let provider = HttpProvider::for_test(
            Some("openai"),
            &server.base_url,
            "sk-test",
            "demo",
            client,
            fast_retry(),
        )
        .unwrap();
        let cancel = CancelToken::new();
        let cancel_for_thread = cancel.clone();
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(100));
            cancel_for_thread.cancel();
        });
        let started = std::time::Instant::now();
        let mut sink = RecordingSink::default();
        let error = provider
            .complete(&request(), &cancel, &mut sink)
            .unwrap_err();
        assert!(matches!(error, ProviderError::Cancelled));
        assert!(
            started.elapsed() < Duration::from_secs(2),
            "取消必须立即打断在途流读取，实际耗时 {:?}",
            started.elapsed()
        );
    }

    struct MockTransport {
        outcomes: Mutex<std::collections::VecDeque<MockOutcome>>,
        requests: Mutex<Vec<String>>,
        urls: Mutex<Vec<String>>,
        idle_timeout: Duration,
    }

    enum MockOutcome {
        Sse(String),
        Error(TransportError),
    }

    impl MockTransport {
        fn new(outcomes: Vec<MockOutcome>) -> Arc<Self> {
            Arc::new(Self {
                outcomes: Mutex::new(outcomes.into()),
                requests: Mutex::new(Vec::new()),
                urls: Mutex::new(Vec::new()),
                idle_timeout: Duration::from_secs(30),
            })
        }

        fn requests(&self) -> Vec<String> {
            self.requests.lock().unwrap().clone()
        }

        fn urls(&self) -> Vec<String> {
            self.urls.lock().unwrap().clone()
        }
    }

    impl StreamTransport for MockTransport {
        fn post_stream<'a>(
            &'a self,
            url: &'a str,
            _headers: &'a [(&'a str, &'a str)],
            body: &'a Value,
        ) -> std::pin::Pin<
            Box<
                dyn std::future::Future<
                        Output = agent_transport::TransportResult<agent_transport::StreamResponse>,
                    > + Send
                    + 'a,
            >,
        > {
            self.urls.lock().unwrap().push(url.to_string());
            self.requests.lock().unwrap().push(body.to_string());
            let outcome = self
                .outcomes
                .lock()
                .unwrap()
                .pop_front()
                .expect("mock transport 脚本耗尽");
            Box::pin(async move {
                match outcome {
                    MockOutcome::Error(error) => Err(error),
                    MockOutcome::Sse(payload) => {
                        let mut parser = agent_transport::SseParser::new();
                        let events: Vec<_> = parser
                            .push(payload.as_bytes())
                            .into_iter()
                            .map(Ok)
                            .collect();
                        Ok(agent_transport::StreamResponse {
                            status: 200,
                            events: Box::pin(futures_util::stream::iter(events)),
                        })
                    }
                }
            })
        }

        fn stream_idle_timeout(&self) -> Duration {
            self.idle_timeout
        }
    }

    #[test]
    fn mock_transport_retries_http_status_and_stream_errors_in_order() {
        let transport = MockTransport::new(vec![
            MockOutcome::Error(TransportError::Status {
                status: 503,
                body: "busy".to_string(),
                retry_after_ms: None,
            }),
            MockOutcome::Sse(
                "data: {\"error\":{\"message\":\"rate limit, try again in 1ms\",\"type\":\"rate_limit_error\",\"code\":\"rate_limit_exceeded\"}}\n\n"
                    .to_string(),
            ),
            MockOutcome::Sse(openai_sse("最终回答", "stop", Some(("5", "2")))),
        ]);
        let provider = HttpProvider::for_test_transport(
            Some("openai"),
            "https://mock.local/v1",
            "sk-test",
            "demo",
            transport.clone(),
            RetryConfig {
                request_max_retries: 1,
                stream_max_retries: 2,
                base_delay_ms: 1,
            },
        )
        .unwrap();
        let cancel = CancelToken::new();
        let mut sink = RecordingSink::default();
        let response = provider
            .complete(&request(), &cancel, &mut sink)
            .expect("mock 脚本应成功");
        assert_eq!(response.content, "最终回答");
        assert_eq!(response.retries, 2);
        assert_eq!(transport.requests().len(), 3);
        assert_eq!(sink.retries.len(), 2);
        assert_eq!(sink.retries[0].2, "request");
        assert_eq!(sink.retries[1].2, "stream");
        assert_eq!(sink.retries[1].1, 1);
    }

    #[test]
    fn mock_transport_premature_eof_is_retried() {
        let transport = MockTransport::new(vec![
            MockOutcome::Sse("data: {\"choices\":[{\"delta\":{}}]}\n\n".to_string()),
            MockOutcome::Sse(openai_sse("完整", "stop", None)),
        ]);
        let provider = HttpProvider::for_test_transport(
            Some("openai"),
            "https://mock.local/v1",
            "sk-test",
            "demo",
            transport.clone(),
            RetryConfig {
                request_max_retries: 0,
                stream_max_retries: 1,
                base_delay_ms: 1,
            },
        )
        .unwrap();
        let cancel = CancelToken::new();
        let mut sink = RecordingSink::default();
        let response = provider
            .complete(&request(), &cancel, &mut sink)
            .expect("EOF 后应重连成功");
        assert_eq!(response.content, "完整");
        assert_eq!(response.retries, 1);
        assert_eq!(transport.requests().len(), 2);
    }

    #[test]
    fn mock_transport_claude_and_gemini_tool_calls_are_parsed() {
        // Claude：thinking 增量 + tool_use 分片 + message_delta stop_reason=tool_use。
        let claude_sse = concat!(
            "event: message_start\ndata: {\"type\":\"message_start\",\"message\":{\"usage\":{\"input_tokens\":9,\"output_tokens\":1}}}\n\n",
            "event: content_block_start\ndata: {\"type\":\"content_block_start\",\"index\":0,\"content_block\":{\"type\":\"thinking\"}}\n\n",
            "event: content_block_delta\ndata: {\"type\":\"content_block_delta\",\"delta\":{\"type\":\"thinking_delta\",\"thinking\":\"先思考\"}}\n\n",
            "event: content_block_stop\ndata: {\"type\":\"content_block_stop\",\"index\":0}\n\n",
            "event: content_block_start\ndata: {\"type\":\"content_block_start\",\"index\":1,\"content_block\":{\"type\":\"tool_use\",\"id\":\"toolu_1\",\"name\":\"echo\"}}\n\n",
            "event: content_block_delta\ndata: {\"type\":\"content_block_delta\",\"delta\":{\"type\":\"input_json_delta\",\"partial_json\":\"{\\\"text\\\":\\\"hi\\\"}\"}}\n\n",
            "event: content_block_stop\ndata: {\"type\":\"content_block_stop\",\"index\":1}\n\n",
            "event: message_delta\ndata: {\"type\":\"message_delta\",\"delta\":{\"stop_reason\":\"tool_use\"},\"usage\":{\"output_tokens\":4}}\n\n",
            "event: message_stop\ndata: {\"type\":\"message_stop\"}\n\n"
        );
        let transport = MockTransport::new(vec![MockOutcome::Sse(claude_sse.to_string())]);
        let provider = HttpProvider::for_test_transport(
            Some("anthropic"),
            "https://mock.local",
            "sk-test",
            "claude-sonnet-4",
            transport,
            RetryConfig {
                request_max_retries: 0,
                stream_max_retries: 0,
                base_delay_ms: 1,
            },
        )
        .unwrap();
        let cancel = CancelToken::new();
        let mut sink = RecordingSink::default();
        let response = provider
            .complete(&request(), &cancel, &mut sink)
            .expect("claude 流应解析成功");
        assert_eq!(sink.reasoning, "先思考");
        assert_eq!(response.tool_calls.len(), 1);
        assert_eq!(response.tool_calls[0].id, "toolu_1");
        assert_eq!(response.tool_calls[0].name, "echo");
        assert_eq!(response.tool_calls[0].arguments, "{\"text\":\"hi\"}");
        assert_eq!(response.finish_reason.as_deref(), Some("tool_use"));
        assert_eq!(
            response.usage,
            Some(TokenUsage {
                prompt_tokens: 9,
                completion_tokens: 4,
                ..Default::default()
            })
        );

        // Gemini：thought 文本 + functionCall。
        let gemini_sse = concat!(
            "data: {\"candidates\":[{\"content\":{\"parts\":[{\"text\":\"想一想\",\"thought\":true}]}}]}\n\n",
            "data: {\"candidates\":[{\"content\":{\"parts\":[{\"functionCall\":{\"name\":\"echo\",\"args\":{\"text\":\"hi\"}}}]},\"finishReason\":\"STOP\"}],\"usageMetadata\":{\"promptTokenCount\":3,\"candidatesTokenCount\":2,\"thoughtsTokenCount\":1}}\n\n"
        );
        let transport = MockTransport::new(vec![MockOutcome::Sse(gemini_sse.to_string())]);
        let provider = HttpProvider::for_test_transport(
            Some("gemini"),
            "https://mock.local",
            "sk-test",
            "gemini-2.0-flash",
            transport,
            RetryConfig {
                request_max_retries: 0,
                stream_max_retries: 0,
                base_delay_ms: 1,
            },
        )
        .unwrap();
        let mut sink = RecordingSink::default();
        let response = provider
            .complete(&request(), &cancel, &mut sink)
            .expect("gemini 流应解析成功");
        assert_eq!(sink.reasoning, "想一想");
        assert_eq!(response.tool_calls.len(), 1);
        assert_eq!(response.tool_calls[0].name, "echo");
        assert_eq!(response.tool_calls[0].arguments, "{\"text\":\"hi\"}");
        assert_eq!(response.usage.map(|usage| usage.reasoning_tokens), Some(1));
    }

    #[test]
    fn deepseek_request_carries_effort_and_assistant_reasoning_content() {
        let transport = MockTransport::new(vec![MockOutcome::Sse(openai_sse(
            "答",
            "stop",
            Some(("1", "1")),
        ))]);
        let provider = HttpProvider::for_test_transport(
            Some("openai"),
            "https://api.deepseek.com",
            "sk-test",
            "deepseek-flash",
            transport.clone(),
            RetryConfig {
                request_max_retries: 0,
                stream_max_retries: 0,
                base_delay_ms: 1,
            },
        )
        .unwrap();
        let mut assistant = Message::assistant("答");
        assistant.reasoning_content = Some("先前思考".to_string());
        let mut chat_request = request();
        let messages = [Message::user("问"), assistant];
        chat_request.messages = &messages;
        chat_request.reasoning_effort = Some("max");
        let cancel = CancelToken::new();
        let mut sink = RecordingSink::default();
        provider
            .complete(&chat_request, &cancel, &mut sink)
            .expect("mock 应成功");
        let body: Value = serde_json::from_str(&transport.requests()[0]).unwrap();
        assert_eq!(body["thinking"]["type"], "enabled");
        assert_eq!(body["reasoning_effort"], "max");
        assert_eq!(body["messages"][1]["reasoning_content"], "先前思考");
    }

    #[test]
    fn custom_model_capabilities_control_request_body() {
        let transport = MockTransport::new(vec![MockOutcome::Sse(openai_sse(
            "答",
            "stop",
            Some(("1", "1")),
        ))]);
        let config = agent_models::normalize_local_custom_model(&json!({
            "id": "deepseek-flash",
            "temperature": 0.25,
            "maxInputTokens": 128000,
            "maxOutputTokens": 4096,
            "supportsToolCall": false,
            "supportsReasoning": true,
            "onlyReasoning": true,
            "reasoning": {
                "defaultEffort": "high",
                "supportedEfforts": ["low", "high", "max"]
            }
        }))
        .unwrap();
        let provider = HttpProvider::for_test_transport(
            Some("openai"),
            "https://api.deepseek.com",
            "sk-test",
            "deepseek-flash",
            transport.clone(),
            RetryConfig {
                request_max_retries: 0,
                stream_max_retries: 0,
                base_delay_ms: 1,
            },
        )
        .unwrap()
        .with_model_config(Some(config));
        let mut chat_request = request();
        let tools = [ToolSpec {
            execution: Default::default(),
            name: "echo".to_string(),
            description: "echo text".to_string(),
            parameters: agent_core::Json::obj([("type", agent_core::Json::str("object"))]),
        }];
        chat_request.tools = &tools;
        // 强制思考模型：即使传 none 也按 defaultEffort 开启。
        chat_request.reasoning_effort = Some("none");
        let cancel = CancelToken::new();
        let mut sink = RecordingSink::default();
        provider
            .complete(&chat_request, &cancel, &mut sink)
            .expect("mock 应成功");
        let body: Value = serde_json::from_str(&transport.requests()[0]).unwrap();
        assert!(body.get("tools").is_none());
        assert!(body.get("tool_choice").is_none());
        assert_eq!(body["temperature"], 0.25);
        assert_eq!(body["max_tokens"], 4096);
        assert_eq!(body["thinking"]["type"], "enabled");
        assert_eq!(body["reasoning_effort"], "high");
    }

    #[test]
    fn custom_model_disabled_reasoning_and_missing_sampling_fields_are_omitted() {
        let transport = MockTransport::new(vec![MockOutcome::Sse(openai_sse(
            "答",
            "stop",
            Some(("1", "1")),
        ))]);
        let config = agent_models::normalize_local_custom_model(&json!({
            "id": "deepseek-flash",
            "supportsToolCall": true,
            "supportsReasoning": false
        }))
        .unwrap();
        let provider = HttpProvider::for_test_transport(
            Some("openai"),
            "https://api.deepseek.com",
            "sk-test",
            "deepseek-flash",
            transport.clone(),
            RetryConfig {
                request_max_retries: 0,
                stream_max_retries: 0,
                base_delay_ms: 1,
            },
        )
        .unwrap()
        .with_model_config(Some(config));
        let mut assistant = Message::assistant("答");
        assistant.reasoning_content = Some("先前思考".to_string());
        let mut chat_request = request();
        let messages = [Message::user("问"), assistant];
        chat_request.messages = &messages;
        let tools = [ToolSpec {
            execution: Default::default(),
            name: "echo".to_string(),
            description: "echo text".to_string(),
            parameters: agent_core::Json::obj([("type", agent_core::Json::str("object"))]),
        }];
        chat_request.tools = &tools;
        chat_request.reasoning_effort = Some("max");
        let cancel = CancelToken::new();
        let mut sink = RecordingSink::default();
        provider
            .complete(&chat_request, &cancel, &mut sink)
            .expect("mock 应成功");
        let body: Value = serde_json::from_str(&transport.requests()[0]).unwrap();
        // 工具调用开启 → 工具定义保留。
        assert_eq!(body["tools"][0]["function"]["name"], "echo");
        // 自定义模型未配置温度/输出长度 → 省略。
        assert!(body.get("temperature").is_none());
        assert!(body.get("max_tokens").is_none());
        // 不支持推理 → 不注入思考参数，也不回传历史 reasoning_content。
        assert!(body.get("thinking").is_none());
        assert!(body.get("reasoning_effort").is_none());
        assert!(body["messages"][1].get("reasoning_content").is_none());
    }

    fn responses_sse(events: &[&str]) -> String {
        events
            .iter()
            .map(|event| format!("data: {event}\n\n"))
            .collect()
    }

    fn responses_provider(
        transport: Arc<MockTransport>,
        model_config: Option<CustomModel>,
    ) -> HttpProvider {
        HttpProvider::for_test_transport(
            Some("openai"),
            "https://api.openai.com/v1",
            "sk-test",
            "gpt-5",
            transport,
            RetryConfig {
                request_max_retries: 0,
                stream_max_retries: 0,
                base_delay_ms: 1,
            },
        )
        .unwrap()
        .with_model_config(model_config)
        .with_openai_api(Some("responses"))
        .unwrap()
    }

    #[test]
    fn openai_responses_streams_text_reasoning_tools_usage_and_replays_history() {
        let transport = MockTransport::new(vec![
            MockOutcome::Sse(responses_sse(&[
                r#"{"type":"response.reasoning_summary_text.delta","delta":"思考"}"#,
                r#"{"type":"response.output_text.delta","delta":"你好"}"#,
                r#"{"type":"response.output_item.added","item":{"type":"function_call","id":"fc_1","call_id":"call_1","name":"echo","arguments":""}}"#,
                r#"{"type":"response.function_call_arguments.delta","item_id":"fc_1","delta":"{\"text\":\"hi\"}"}"#,
                r#"{"type":"response.completed","response":{"status":"completed","output":[{"type":"message","content":[{"type":"output_text","text":"你好"}]},{"type":"function_call","id":"fc_1","call_id":"call_1","name":"echo","arguments":"{\"text\":\"hi\"}"}],"usage":{"input_tokens":31,"output_tokens":9,"input_tokens_details":{"cached_tokens":5},"output_tokens_details":{"reasoning_tokens":2}}}}"#,
            ])),
            MockOutcome::Sse(responses_sse(&[
                r#"{"type":"response.output_text.delta","delta":"完成"}"#,
                r#"{"type":"response.completed","response":{"status":"completed","output":[{"type":"message","content":[{"type":"output_text","text":"完成"}]}],"usage":{"input_tokens":40,"output_tokens":3}}}"#,
            ])),
        ]);
        let provider = responses_provider(transport.clone(), None);
        let mut chat_request = request();
        let tools = [ToolSpec {
            execution: Default::default(),
            name: "echo".to_string(),
            description: "echo text".to_string(),
            parameters: agent_core::Json::obj([("type", agent_core::Json::str("object"))]),
        }];
        chat_request.tools = &tools;
        chat_request.reasoning_effort = Some("medium");
        let cancel = CancelToken::new();
        let mut sink = RecordingSink::default();
        let response = provider
            .complete(&chat_request, &cancel, &mut sink)
            .expect("responses mock 应成功");
        assert_eq!(response.content, "你好");
        assert_eq!(sink.text, "你好");
        assert_eq!(sink.reasoning, "思考");
        assert_eq!(response.tool_calls.len(), 1);
        assert_eq!(response.tool_calls[0].id, "call_1");
        assert_eq!(response.tool_calls[0].name, "echo");
        assert_eq!(response.tool_calls[0].arguments, "{\"text\":\"hi\"}");
        assert_eq!(response.finish_reason.as_deref(), Some("stop"));
        assert_eq!(
            response.usage,
            Some(TokenUsage {
                prompt_tokens: 31,
                completion_tokens: 9,
                cached_prompt_tokens: 5,
                cache_write_prompt_tokens: 0,
                reasoning_tokens: 2,
            })
        );
        assert!(
            transport.urls()[0].ends_with("/responses"),
            "请求地址应为 /responses：{}",
            transport.urls()[0]
        );
        let body: Value = serde_json::from_str(&transport.requests()[0]).unwrap();
        assert_eq!(body["input"][0]["role"], "user");
        assert_eq!(body["input"][0]["content"], "hi");
        assert!(body.get("messages").is_none());
        assert_eq!(body["tools"][0]["type"], "function");
        assert_eq!(body["tools"][0]["name"], "echo");
        assert_eq!(body["tool_choice"], "auto");
        assert_eq!(body["reasoning"]["effort"], "medium");
        assert!(body.get("reasoning_effort").is_none());
        assert_eq!(body["stream"], true);

        // 第二轮：助手 tool_calls 与工具结果回灌为 function_call / function_call_output 条目。
        let mut followup = request();
        let messages = [
            Message::system("系统提示"),
            Message::user("hi"),
            Message::assistant_with_tool_calls(
                "",
                vec![ToolCall {
                    id: "call_1".to_string(),
                    name: "echo".to_string(),
                    arguments: "{\"text\":\"hi\"}".to_string(),
                }],
            ),
            Message::tool_result("call_1", "hi"),
        ];
        followup.messages = &messages;
        let mut sink2 = RecordingSink::default();
        let second = provider
            .complete(&followup, &cancel, &mut sink2)
            .expect("第二轮 responses mock 应成功");
        assert_eq!(second.content, "完成");
        assert_eq!(second.usage.map(|usage| usage.prompt_tokens), Some(40));
        let body2: Value = serde_json::from_str(&transport.requests()[1]).unwrap();
        assert_eq!(body2["instructions"], "系统提示");
        assert_eq!(body2["input"][0]["role"], "user");
        assert_eq!(body2["input"][1]["type"], "function_call");
        assert_eq!(body2["input"][1]["call_id"], "call_1");
        assert_eq!(body2["input"][2]["type"], "function_call_output");
        assert_eq!(body2["input"][2]["call_id"], "call_1");
        assert_eq!(body2["input"][2]["output"], "hi");
    }

    #[test]
    fn openai_responses_incomplete_returns_response_incomplete_with_usage() {
        let transport = MockTransport::new(vec![MockOutcome::Sse(responses_sse(&[
            r#"{"type":"response.output_text.delta","delta":"半截"}"#,
            r#"{"type":"response.incomplete","response":{"status":"incomplete","incomplete_details":{"reason":"max_output_tokens"},"output":[],"usage":{"input_tokens":10,"output_tokens":5,"input_tokens_details":{"cached_tokens":2}}}}"#,
        ]))]);
        let provider = responses_provider(transport, None);
        let cancel = CancelToken::new();
        let mut sink = RecordingSink::default();
        let error = provider
            .complete(&request(), &cancel, &mut sink)
            .expect_err("截断应返回 ResponseIncomplete");
        match error {
            ProviderError::ResponseIncomplete { reason, usage } => {
                assert_eq!(reason, "max_output_tokens");
                assert_eq!(
                    usage,
                    Some(TokenUsage {
                        prompt_tokens: 10,
                        completion_tokens: 5,
                        cached_prompt_tokens: 2,
                        cache_write_prompt_tokens: 0,
                        reasoning_tokens: 0,
                    })
                );
            }
            other => panic!("期望 ResponseIncomplete，实际 {other:?}"),
        }
        assert_eq!(sink.text, "半截");
    }

    #[test]
    fn openai_responses_failed_event_maps_error_codes() {
        let transport = MockTransport::new(vec![MockOutcome::Sse(responses_sse(&[
            r#"{"type":"response.failed","response":{"status":"failed","error":{"code":"context_length_exceeded","message":"too long"}}}"#,
        ]))]);
        let provider = responses_provider(transport, None);
        let cancel = CancelToken::new();
        let mut sink = RecordingSink::default();
        let error = provider
            .complete(&request(), &cancel, &mut sink)
            .expect_err("response.failed 应映射为结构化错误");
        assert!(matches!(error, ProviderError::ContextWindowExceeded(_)));
    }

    #[test]
    fn openai_responses_stream_without_terminal_is_a_stream_error() {
        let transport = MockTransport::new(vec![MockOutcome::Sse(responses_sse(&[
            r#"{"type":"response.output_text.delta","delta":"半截"}"#,
        ]))]);
        let provider = responses_provider(transport, None);
        let cancel = CancelToken::new();
        let mut sink = RecordingSink::default();
        let error = provider
            .complete(&request(), &cancel, &mut sink)
            .expect_err("无终态事件应由流级重试处理");
        assert!(matches!(error, ProviderError::Stream(_)));
        assert_eq!(sink.text, "半截");
    }

    #[test]
    fn openai_responses_respects_custom_model_capabilities() {
        let transport = MockTransport::new(vec![MockOutcome::Sse(responses_sse(&[
            r#"{"type":"response.output_text.delta","delta":"答"}"#,
            r#"{"type":"response.completed","response":{"status":"completed","output":[],"usage":{"input_tokens":1,"output_tokens":1}}}"#,
        ]))]);
        let config = agent_models::normalize_local_custom_model(&json!({
            "id": "gpt-5",
            "temperature": 0.25,
            "maxOutputTokens": 2048,
            "supportsToolCall": false,
            "supportsReasoning": false
        }))
        .unwrap();
        let provider = responses_provider(transport.clone(), Some(config));
        let mut chat_request = request();
        let tools = [ToolSpec {
            execution: Default::default(),
            name: "echo".to_string(),
            description: "e".to_string(),
            parameters: agent_core::Json::obj([("type", agent_core::Json::str("object"))]),
        }];
        chat_request.tools = &tools;
        chat_request.reasoning_effort = Some("high");
        let cancel = CancelToken::new();
        let mut sink = RecordingSink::default();
        provider
            .complete(&chat_request, &cancel, &mut sink)
            .expect("mock 应成功");
        let body: Value = serde_json::from_str(&transport.requests()[0]).unwrap();
        assert!(body.get("tools").is_none());
        assert!(body.get("tool_choice").is_none());
        assert!(body.get("reasoning").is_none());
        assert_eq!(body["temperature"], 0.25);
        assert_eq!(body["max_output_tokens"], 2048);
    }

    #[test]
    fn with_openai_api_selects_transport_and_rejects_unknown() {
        let transport = MockTransport::new(vec![MockOutcome::Sse(openai_sse("答", "stop", None))]);
        let make = || {
            HttpProvider::for_test_transport(
                Some("openai"),
                "https://api.openai.com/v1",
                "sk-test",
                "gpt-5",
                transport.clone(),
                RetryConfig {
                    request_max_retries: 0,
                    stream_max_retries: 0,
                    base_delay_ms: 1,
                },
            )
            .unwrap()
        };
        assert!(make().with_openai_api(Some("bogus")).is_err());
        let provider = make().with_openai_api(Some("chat")).unwrap();
        let cancel = CancelToken::new();
        let mut sink = RecordingSink::default();
        provider
            .complete(&request(), &cancel, &mut sink)
            .expect("chat 端点 mock 应成功");
        assert!(transport.urls()[0].ends_with("/chat/completions"));
    }
    mod regressions {
        use super::*;
        include!("provider_regressions.rs");
    }
    #[test]
    fn precise_audio_error_classification_for_http_and_streams() {
        use AudioInputErrorKind::*;
        for (code, message, expected) in [
            (
                "audio_too_large",
                "The combined audio input is too large.",
                CombinedTooLarge,
            ),
            (
                "audio_too_large",
                "The combined audio input is too large. Retry later.",
                UnknownSizeLimit,
            ),
            (
                "audio_too_large",
                "Audio duration 1260.01 exceeds maximum duration of 1200.0.",
                RecordingTooLong,
            ),
            (
                "audio_too_large",
                "Audio duration NaN exceeds maximum duration of 1200.0.",
                UnknownSizeLimit,
            ),
            (
                "audio_too_large",
                "Audio must be less than 100.0 MB in size.",
                Recording,
            ),
            (
                "invalid_audio",
                "The combined audio input is too large.",
                Recording,
            ),
        ] {
            let error = json!({"code":code,"message":message});
            let body = json!({"error":error}).to_string();
            let failed = json!({"type":"response.failed","response":{"error":error}}).to_string();
            let nested = json!({"type":"error","error":error}).to_string();
            let p = responses_provider(
                MockTransport::new(vec![
                    MockOutcome::Sse(responses_sse(&[&failed])),
                    MockOutcome::Sse(responses_sse(&[&nested])),
                ]),
                None,
            );
            for e in [
                classify_http_error(400, &body, None),
                p.complete(
                    &request(),
                    &CancelToken::new(),
                    &mut RecordingSink::default(),
                )
                .unwrap_err(),
                p.complete(
                    &request(),
                    &CancelToken::new(),
                    &mut RecordingSink::default(),
                )
                .unwrap_err(),
            ] {
                assert!(
                    matches!(e, ProviderError::InvalidAudioInput { kind, .. } if kind == expected)
                );
            }
            assert!(!matches!(
                classify_http_error(503, &body, None),
                ProviderError::InvalidAudioInput { .. }
            ));
        }
        let unknown_file = json!({"error":{"message":UNKNOWN_INPUT_FILE}}).to_string();
        assert!(classify_http_error(404, &unknown_file, None).is_unknown_file());
        assert!(classify_http_error(404, UNKNOWN_INPUT_FILE, None).is_unknown_file());
        assert!(!classify_http_error(400, &unknown_file, None).is_unknown_file());
        assert!(!classify_http_error(404, "not found", None).is_unknown_file());
    }
}
