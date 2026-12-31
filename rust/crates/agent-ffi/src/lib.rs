//! 组合根与 UniFFI 出口：编译期内嵌装配产物、按 feature 显式注册工具处理器、
//! 初始化校验（指纹自校验 + 注册集合一致性）、预览查询与会话启动/取消。

uniffi::setup_scaffolding!();

use agent_core::Artifact;
use agent_core::tool::UI_REFERENCE;
use agent_history::{Conversation, ConversationStore};
use agent_models::{
    LocalCustomModelStore, LocalCustomModels, SaveCustomModelRequest,
    local_custom_models_file_path, strip_custom_local_model_prefix,
};
use agent_protocol::{TokenUsage, TurnMetrics, TurnObserver};
use agent_runtime::compact::{CompactionEvent, CompactionPhase, CompactionReason};
use agent_runtime::{
    HistorySink, HttpProvider, RetryConfig, RuntimeConfig, RuntimeError, SessionListener,
    ToolRegistry, check_session_ready, run_session_with_history_persisting, verify_artifact,
};
use agent_transport::{HttpClient, HttpConfig};
use agent_usage::{
    ContextUsageSnapshot, UsageByCategory, UsageCache, UsageUpdate, compute_usage_by_category,
    create_incremental_usage_by_category_cache, measure_incremental_usage_by_category,
    runtime_messages_to_history_items, to_context_usage_snapshot, tool_specs_to_values,
};
use std::collections::BTreeSet;
use std::fmt;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};

mod generated {
    include!(concat!(env!("OUT_DIR"), "/registry.rs"));
}

mod context_input;
use context_input::ContextInput;
mod linux;
pub use linux::{FfiLinuxControl, FfiLinuxHost, FfiLinuxResult};
mod pin_request;
pub use pin_request::{FfiPinChoice, FfiPinDecision};

/// 编译期内嵌产物：预览与运行时消费同一份字节。
const EMBEDDED_ARTIFACT: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/agent-artifact.json"));

/// 结构化跨 FFI 错误：携带错误码与中文原因。
#[derive(Debug, Clone, uniffi::Error)]
pub enum AgentFfiError {
    Init { code: String, detail: String },
    Session { code: String, detail: String },
}

impl fmt::Display for AgentFfiError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            AgentFfiError::Init { code, detail } => write!(f, "{code}：{detail}"),
            AgentFfiError::Session { code, detail } => write!(f, "{code}：{detail}"),
        }
    }
}

impl std::error::Error for AgentFfiError {}

#[derive(Debug, Clone, uniffi::Record)]
pub struct ModuleInfo {
    pub id: String,
    pub version: String,
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct ToolInfo {
    pub name: String,
    pub description: String,
    pub parameters_json: String,
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct AssemblyPreview {
    pub fingerprint: String,
    pub format_version: u32,
    pub assembler_version: String,
    pub modules: Vec<ModuleInfo>,
    pub prompt: String,
    pub tools: Vec<ToolInfo>,
    pub permissions: Vec<String>,
    pub token_estimate: u32,
    pub prompt_char_count: u32,
    pub has_model: bool,
    pub model_protocols: Vec<String>,
    pub model_credential: Option<String>,
    pub require_final_answer: bool,
}

/// 历史消息角色。
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum FfiRole {
    User,
    Assistant,
    Tool,
}

/// 历史消息中的一次助手工具调用。
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct FfiToolCall {
    pub id: String,
    pub name: String,
    pub arguments: String,
}

/// 结构化历史消息：支持 assistant tool_calls 与工具结果回灌。
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct FfiMessage {
    pub role: FfiRole,
    pub content: String,
    pub tool_calls: Vec<FfiToolCall>,
    pub tool_call_id: Option<String>,
    pub tool_is_error: Option<bool>,
    pub tool_truncated: Option<bool>,
    pub reasoning_content: Option<String>,
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct SessionRequest {
    pub prompt: String,
    /// 目标会话 ID；为空时由 Rust 新建一个会话 ID（可通过 SessionHandle 获取）。
    pub conversation_id: Option<String>,
    /// `openai` / `anthropic` / `gemini`；留空按 OpenAI 兼容处理。
    pub protocol: Option<String>,
    /// OpenAI 端点：`chat`（缺省，`/chat/completions`）或 `responses`（`/responses`）。
    pub api: Option<String>,
    pub base_url: String,
    pub api_key: String,
    pub model: String,
    /// 思考强度档位（来自 `reasoning_effort_table` 的 value）；为空不指定。
    pub reasoning_effort: Option<String>,
}

/// 思考强度选择项（由 Rust 档位表按供应商/协议给出）。
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct FfiReasoningEffortOption {
    pub value: String,
    pub label: String,
}

/// 某个供应商/协议对应的思考强度档位表。
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct FfiReasoningEffortTable {
    /// 识别出的供应商标识（deepseek / openai / anthropic / gemini / generic）。
    pub provider: String,
    pub default_value: String,
    pub options: Vec<FfiReasoningEffortOption>,
}

/// 本地自定义模型列表（对应扩展 `LocalCustomModelCore.list/save/delete` 的返回）。
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct FfiLocalCustomModels {
    /// 规范化后的模型数组 JSON（字段名与 `models.json` 一致）。
    pub models_json: String,
    pub available_models: Vec<String>,
    /// `models.json` 绝对/完整路径。
    pub path: String,
}

/// 上下文长度候选档位（label 如 `32K` / `128K` / `1M`）。
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct FfiContextWindowChoice {
    pub label: String,
    pub tokens: i64,
}

/// 模型能力与运行时解析结果（供上层展示/选择，与请求构造使用同一套规则）。
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct FfiModelSettings {
    pub provider: String,
    pub supports_tool_call: bool,
    pub supports_images: bool,
    pub supports_reasoning: bool,
    pub only_reasoning: bool,
    pub is_thinking_forced: bool,
    pub can_toggle_thinking: bool,
    pub is_thinking: bool,
    pub reasoning_effort: Option<String>,
    pub max_input_tokens: Option<i64>,
    pub max_output_tokens: Option<i64>,
    pub temperature: Option<f64>,
    pub context_length: Option<String>,
    pub context_tokens: Option<i64>,
    pub context_choices: Vec<FfiContextWindowChoice>,
    /// `omit` / `direct`。
    pub image_input_mode: String,
}

/// 历史会话摘要（侧边栏列表使用）。
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct FfiConversationSummary {
    pub id: String,
    pub title: String,
    pub updated_at_ms: u64,
    pub message_count: u32,
}

/// 完整历史会话。
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct FfiConversation {
    pub id: String,
    pub title: String,
    pub updated_at_ms: u64,
    pub messages: Vec<FfiMessage>,
}

/// 一段流式增量的类型：正文或思考内容。
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum FfiDeltaKind {
    Text,
    Reasoning,
}

#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct FfiLoopMetrics {
    pub model_call: u32,
    pub model_ms: u64,
    pub prompt_tokens: Option<u64>,
    pub tool_calls: u32,
    pub tool_wait_ms: u64,
    pub tools_enabled: bool,
    pub success: bool,
}

/// 一轮对话的观测指标，会话结束时回调一次。
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct FfiTurnMetrics {
    pub turn_id: u64,
    pub latency_ms: u64,
    pub first_token_ms: Option<u64>,
    pub prompt_tokens: u64,
    pub completion_tokens: u64,
    pub cached_prompt_tokens: u64,
    pub cache_write_prompt_tokens: u64,
    pub reasoning_tokens: u64,
    pub has_usage: bool,
    pub retries: u32,
    pub model_calls: u32,
    pub tool_rounds: u32,
    pub tool_wait_ms: u64,
    pub rounds: Vec<FfiLoopMetrics>,
    pub tool_calls: u32,
    pub success: bool,
}

/// 五类上下文用量（对应 usageByCategory，version=1）。
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct FfiUsageByCategory {
    pub system_prompt: i64,
    pub conversation: i64,
    pub tools: i64,
    pub mcp: i64,
    pub skills: i64,
    pub version: u32,
}

/// 上下文用量快照（对应扩展 toContextUsageSnapshot / getContextUsage）。
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct FfiContextUsageSnapshot {
    pub conversation_id: String,
    pub last_tokens: i64,
    pub context_size: Option<i64>,
    pub usage_by_category: Option<FfiUsageByCategory>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum FfiCompactionPhase {
    Started,
    Progress,
    Retrying,
    Completed,
    Failed,
    Cancelled,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum FfiCompactionReason {
    Budget,
    ContextLimit,
    PostTurn,
    Manual,
}

#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct FfiCompactionEvent {
    pub id: i64,
    pub phase: FfiCompactionPhase,
    pub reason: FfiCompactionReason,
    pub before_tokens: i64,
    pub after_tokens: Option<i64>,
    pub context_size: Option<i64>,
    pub before_messages: i32,
    pub after_messages: Option<i32>,
    pub summary_chars: i32,
    pub summary: Option<String>,
    pub retries: i32,
}

impl From<CompactionEvent> for FfiCompactionEvent {
    fn from(event: CompactionEvent) -> Self {
        let count = |n: usize| i32::try_from(n).unwrap_or(i32::MAX);
        Self {
            id: event.id,
            phase: match event.phase {
                CompactionPhase::Started => FfiCompactionPhase::Started,
                CompactionPhase::Progress => FfiCompactionPhase::Progress,
                CompactionPhase::Retrying => FfiCompactionPhase::Retrying,
                CompactionPhase::Completed => FfiCompactionPhase::Completed,
                CompactionPhase::Failed => FfiCompactionPhase::Failed,
                CompactionPhase::Cancelled => FfiCompactionPhase::Cancelled,
            },
            reason: match event.reason {
                CompactionReason::Budget => FfiCompactionReason::Budget,
                CompactionReason::ContextLimit => FfiCompactionReason::ContextLimit,
                CompactionReason::PostTurn => FfiCompactionReason::PostTurn,
                CompactionReason::Manual => FfiCompactionReason::Manual,
            },
            before_tokens: event.before_tokens,
            after_tokens: event.after_tokens,
            context_size: event.context_size,
            before_messages: count(event.before_messages),
            after_messages: event.after_messages.map(count),
            summary_chars: count(event.summary_chars),
            summary: event.summary,
            retries: i32::try_from(event.retries).unwrap_or(i32::MAX),
        }
    }
}

/// 持久化的 context-usage 事实（会话最近一条）。
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct FfiPersistedContextUsage {
    pub context_tokens: i64,
    pub usage_by_category: FfiUsageByCategory,
}

/// turn 用量快照（对应 agent-server buildTurnUsageSnapshot）。
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct FfiTurnUsageSnapshot {
    pub context_tokens: i64,
    pub context_size: Option<i64>,
    pub model_id: Option<String>,
    pub usage_by_category: FfiUsageByCategory,
    pub updated_at_ms: u64,
}

/// 会话事件回调：由 Kotlin 实现。
#[uniffi::export(foreign)]
pub trait FfiSessionListener: Send + Sync {
    fn on_delta(&self, kind: FfiDeltaKind, text: String);
    fn on_tool_call(&self, call_id: String, name: String, arguments: String);
    fn on_tool_result(
        &self,
        call_id: String,
        name: String,
        output: String,
        truncated: bool,
        is_error: bool,
    );
    fn on_error(&self, code: String, message: String);
    fn on_finished(&self);
    fn on_turn_metrics(&self, metrics: FfiTurnMetrics);
    /// 本轮会话结束后推送最新的上下文用量快照。
    fn on_context_usage(&self, snapshot: FfiContextUsageSnapshot);
    fn on_pin_request(
        &self,
        manual: bool,
        choices: Vec<FfiPinChoice>,
        decision: Arc<FfiPinDecision>,
    );
    fn on_compaction(&self, event: FfiCompactionEvent);
    /// 发生一次重试（`layer` 为 `request` / `stream`）。
    fn on_retry(&self, attempt: u32, delay_ms: u64, layer: String);
}

struct FfiListenerAdapter {
    listener: Arc<dyn FfiSessionListener>,
    linux: Option<Arc<linux::LinuxTool>>,
    cancel: agent_core::CancelToken,
}

impl SessionListener for FfiListenerAdapter {
    fn confirm_tool_call(&self, call: &agent_protocol::ToolCall) -> bool {
        self.linux
            .as_ref()
            .is_some_and(|tool| tool.confirm(call, &self.cancel))
    }

    fn select_pins(
        &self,
        reason: CompactionReason,
        choices: &[(usize, &agent_protocol::Message)],
        cancel: &agent_core::CancelToken,
    ) -> Option<Vec<usize>> {
        pin_request::select(self.listener.as_ref(), reason, choices, cancel)
    }

    fn on_compaction(&self, event: CompactionEvent) {
        self.listener.on_compaction(event.into());
    }

    fn on_text_delta(&self, text: &str) {
        self.listener.on_delta(FfiDeltaKind::Text, text.to_string());
    }

    fn on_reasoning_delta(&self, text: &str) {
        self.listener
            .on_delta(FfiDeltaKind::Reasoning, text.to_string());
    }

    fn on_tool_call(&self, call_id: &str, name: &str, arguments: &str) {
        if name == UI_REFERENCE {
            return;
        }
        self.listener
            .on_tool_call(call_id.to_string(), name.to_string(), arguments.to_string());
    }

    fn on_tool_result(
        &self,
        call_id: &str,
        name: &str,
        output: &str,
        truncated: bool,
        is_error: bool,
    ) {
        if name == UI_REFERENCE {
            return;
        }
        self.listener.on_tool_result(
            call_id.to_string(),
            name.to_string(),
            output.to_string(),
            truncated,
            is_error,
        );
    }

    fn on_retry(&self, attempt: u32, delay_ms: u64, layer: &str) {
        self.listener.on_retry(attempt, delay_ms, layer.to_string());
    }
}

struct FfiObserver {
    rounds: Mutex<Vec<FfiLoopMetrics>>,
    listener: Arc<dyn FfiSessionListener>,
}

impl TurnObserver for FfiObserver {
    fn on_turn_started(&self, _turn_id: u64, _input_chars: usize) {}

    fn on_turn_completed(&self, _turn_id: u64, _latency_ms: u64, _usage: Option<TokenUsage>) {}

    fn on_turn_failed(
        &self,
        _turn_id: u64,
        _latency_ms: u64,
        _error: &agent_protocol::ProviderError,
    ) {
    }

    fn on_loop_metrics(&self, metrics: &agent_protocol::LoopMetrics) {
        self.rounds
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .push(FfiLoopMetrics {
                model_call: metrics.model_call,
                model_ms: metrics.model_ms,
                prompt_tokens: metrics.prompt_tokens,
                tool_calls: metrics.tool_calls,
                tool_wait_ms: metrics.tool_wait_ms,
                tools_enabled: metrics.tools_enabled,
                success: metrics.success,
            });
    }

    fn on_turn_metrics(&self, metrics: &TurnMetrics) {
        let rounds = std::mem::take(&mut *self.rounds.lock().unwrap_or_else(|e| e.into_inner()));
        self.listener.on_turn_metrics(FfiTurnMetrics {
            turn_id: metrics.turn_id,
            latency_ms: metrics.latency_ms,
            first_token_ms: metrics.first_token_ms,
            prompt_tokens: metrics.prompt_tokens,
            completion_tokens: metrics.completion_tokens,
            cached_prompt_tokens: metrics.cached_prompt_tokens,
            cache_write_prompt_tokens: metrics.cache_write_prompt_tokens,
            reasoning_tokens: metrics.reasoning_tokens,
            has_usage: metrics.has_usage,
            retries: metrics.retries,
            model_calls: metrics.model_calls,
            tool_rounds: metrics.tool_rounds,
            tool_wait_ms: metrics.tool_wait_ms,
            rounds,
            tool_calls: metrics.tool_calls,
            success: metrics.success,
        });
    }
}

/// 按回合代次提交快照，不把系统提示词写入历史。
struct FfiHistorySink {
    store: Arc<ConversationStore>,
    turn: agent_history::Turn,
    usage_cache: Arc<Mutex<UsageCache>>,
    save_error: Mutex<Option<String>>,
}

impl FfiHistorySink {
    fn take_error(&self) -> Option<String> {
        self.save_error
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .take()
    }

    fn save(&self, messages: &[agent_protocol::Message], compacted: bool) {
        let persisted = match messages.split_first() {
            Some((first, rest)) if first.role == agent_protocol::Role::System => rest,
            _ => messages,
        };
        let mut error = self.save_error.lock().unwrap_or_else(|e| e.into_inner());
        // 压缩前后基线不同，任何一次落盘失败都不可再用后续的短快照覆盖原始记录。
        if (!compacted && persisted.is_empty()) || error.is_some() {
            return;
        }
        if compacted {
            let mut cache = self.usage_cache.lock().unwrap_or_else(|e| e.into_inner());
            match self.store.save_compaction(&self.turn, persisted) {
                Ok(()) => {
                    cache.clear(Some(self.turn.conversation_id()));
                }
                Err(e) => *error = Some(e),
            }
        } else {
            *error = self.store.save_turn_snapshot(&self.turn, persisted).err();
        }
    }
}

impl HistorySink for FfiHistorySink {
    fn on_messages(&self, messages: &[agent_protocol::Message]) {
        self.save(messages, false);
    }

    fn on_compacted(&self, messages: &[agent_protocol::Message]) {
        self.save(messages, true);
    }

    fn commit_context(&self, messages: &[agent_protocol::Message]) -> Result<(), RuntimeError> {
        self.save(messages, true);
        // Abort before the next inference. Do not consume the failure until the
        // turn has stopped so no shorter snapshot can replace the transcript.
        if let Some(detail) = self
            .save_error
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .as_ref()
        {
            return Err(RuntimeError::new("E_CONVERSATION_SAVE", detail.clone()));
        }
        Ok(())
    }
}

#[derive(uniffi::Object)]
pub struct SessionHandle {
    cancel: agent_core::CancelToken,
    conversation_id: String,
}

#[uniffi::export]
impl SessionHandle {
    /// 置位原子取消标志：在循环边界、工具执行边界与网络在途读取处检查。
    pub fn cancel(&self) {
        self.cancel.cancel();
    }

    pub fn is_cancelled(&self) -> bool {
        self.cancel.is_cancelled()
    }

    /// 本次会话所属的会话 ID（新建会话时由 Rust 生成）。
    pub fn conversation_id(&self) -> String {
        self.conversation_id.clone()
    }
}

#[derive(uniffi::Object)]
pub struct AgentRuntime {
    artifact: Arc<Artifact>,
    registry: Arc<ToolRegistry>,
    /// 组合根本次初始化只创建一次，所有会话共享同一 runtime 与 HTTP 连接池。
    runtime: tokio::runtime::Runtime,
    http_client: HttpClient,
    store: Arc<ConversationStore>,
    /// 本地自定义模型能力配置（`<storage_dir>/.codebuddy/models.json`）。
    custom_models: LocalCustomModelStore,
    /// 按会话保存的上下文用量缓存（对应扩展 UsageCache）。
    usage_cache: Arc<Mutex<UsageCache>>,
}

#[uniffi::export]
impl AgentRuntime {
    /// FFI 初始化：注册集合一致性校验 + 内嵌产物指纹自校验 + 格式版本检查；
    /// 任一失败返回结构化错误，拒绝提供服务。`storage_dir` 用于 Rust 侧持久化会话历史。
    #[uniffi::constructor]
    pub fn new(storage_dir: String) -> Result<Arc<Self>, AgentFfiError> {
        create_runtime(EMBEDDED_ARTIFACT, PathBuf::from(storage_dir))
    }

    /// 装配预览查询：一次性解析内嵌产物，无运行时装配开销。
    pub fn preview(&self) -> AssemblyPreview {
        build_preview(&self.artifact)
    }

    /// 历史会话列表（按最近更新时间倒序）。
    pub fn list_conversations(&self) -> Vec<FfiConversationSummary> {
        self.store
            .list()
            .into_iter()
            .map(|summary| FfiConversationSummary {
                id: summary.id,
                title: summary.title,
                updated_at_ms: summary.updated_at_ms,
                message_count: summary.message_count,
            })
            .collect()
    }

    /// 读取一个历史会话的完整消息。
    pub fn get_conversation(&self, id: String) -> Option<FfiConversation> {
        self.store.load(&id).map(conversation_to_ffi)
    }

    /// 删除一个历史会话（同时清除该会话的上下文用量缓存）。
    pub fn delete_conversation(&self, id: String) -> bool {
        // 与回合收尾保持同一锁顺序（usage_cache → store）。回合收尾需要在
        // 写入历史后更新缓存，删除则在注销历史后清缓存。反向获取会在两者
        // 并发时形成死锁，也可能让删除后的迟到回调重新写入缓存。
        let mut cache = self
            .usage_cache
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        let removed = self.store.delete(&id);
        if removed {
            cache.clear(Some(&id));
        }
        removed
    }

    /// 预分配一个草稿会话（对齐 codex `thread/start` 的延迟物化）：
    /// 返回会话 ID 与空消息，不落盘、不出现在历史列表；首次保存消息时才物化。
    pub fn create_conversation(&self) -> FfiConversation {
        conversation_to_ffi(self.store.reserve())
    }

    /// 查询当前供应商/协议配置下可选的思考强度档位（表的唯一来源在 Rust 协议层）：
    /// 若 `model` 在本地 `models.json` 中配置了能力（supportsReasoning / reasoning.supportedEfforts），
    /// 则以模型配置为准；否则退回按供应商/协议识别的目录档位表。
    pub fn reasoning_effort_table(
        &self,
        protocol: String,
        base_url: String,
        model: String,
    ) -> FfiReasoningEffortTable {
        let config = self
            .custom_models
            .find_model(strip_custom_local_model_prefix(&model))
            .ok()
            .flatten();
        let table = agent_protocols::reasoning::table_for_model(
            &protocol,
            &base_url,
            &model,
            config.as_ref(),
        );
        FfiReasoningEffortTable {
            provider: table.provider,
            default_value: table.default_value,
            options: table
                .options
                .into_iter()
                .map(|option| FfiReasoningEffortOption {
                    value: option.value,
                    label: option.label,
                })
                .collect(),
        }
    }

    /// 本地自定义模型文件路径（`<storage_dir>/.codebuddy/models.json`）。
    pub fn local_custom_models_path(&self) -> String {
        self.custom_models.path_string()
    }

    /// 列出规范化后的本地自定义模型。
    pub fn list_local_custom_models(&self) -> Result<FfiLocalCustomModels, AgentFfiError> {
        self.custom_models
            .list()
            .map(local_custom_models_to_ffi)
            .map_err(|error| AgentFfiError::Session {
                code: "E_CUSTOM_MODEL".to_string(),
                detail: error.to_string(),
            })
    }

    /// 保存（新增或覆盖）一个自定义模型能力配置；`model_json` 为模型对象 JSON。
    pub fn save_local_custom_model(
        &self,
        model_json: String,
        previous_id: Option<String>,
        visible: Option<bool>,
    ) -> Result<FfiLocalCustomModels, AgentFfiError> {
        let model: serde_json::Value =
            serde_json::from_str(&model_json).map_err(|error| AgentFfiError::Session {
                code: "E_CUSTOM_MODEL".to_string(),
                detail: format!("模型配置不是合法 JSON：{error}"),
            })?;
        self.custom_models
            .save(SaveCustomModelRequest {
                model,
                previous_id,
                visible,
            })
            .map(local_custom_models_to_ffi)
            .map_err(|error| AgentFfiError::Session {
                code: "E_CUSTOM_MODEL".to_string(),
                detail: error.to_string(),
            })
    }

    /// 删除一个本地自定义模型。
    pub fn delete_local_custom_model(
        &self,
        id: String,
    ) -> Result<FfiLocalCustomModels, AgentFfiError> {
        self.custom_models
            .delete(&id)
            .map(local_custom_models_to_ffi)
            .map_err(|error| AgentFfiError::Session {
                code: "E_CUSTOM_MODEL".to_string(),
                detail: error.to_string(),
            })
    }

    /// 解析某个模型的能力与运行时设置（与 `start_session` 构造请求使用同一套 Rust 规则）：
    /// 工具调用/图片开关、推理开关与档位 clamp、最大输入/输出 token、温度、上下文长度候选与预算。
    pub fn model_runtime_settings(
        &self,
        protocol: String,
        base_url: String,
        model: String,
        reasoning_effort: Option<String>,
        context_length: Option<String>,
    ) -> FfiModelSettings {
        let clean_model = strip_custom_local_model_prefix(model.trim());
        let config = self.custom_models.find_model(clean_model).ok().flatten();
        let provider = agent_protocols::reasoning::table_for_model(
            &protocol,
            &base_url,
            &model,
            config.as_ref(),
        )
        .provider;
        let context_resolution = config
            .as_ref()
            .map(agent_models::resolve_model_context_window)
            .unwrap_or_default();
        let Some(config) = config else {
            return FfiModelSettings {
                provider,
                supports_tool_call: true,
                supports_images: true,
                supports_reasoning: false,
                only_reasoning: false,
                is_thinking_forced: false,
                can_toggle_thinking: false,
                is_thinking: false,
                reasoning_effort: None,
                max_input_tokens: None,
                max_output_tokens: agent_models::resolve_max_output_tokens(None, None, false),
                temperature: None,
                context_length: None,
                context_tokens: None,
                context_choices: Vec::new(),
                image_input_mode: "direct".to_string(),
            };
        };
        let requested = reasoning_effort
            .as_deref()
            .map(str::trim)
            .filter(|value| !value.is_empty());
        let is_none = requested
            .map(|value| value.eq_ignore_ascii_case("none"))
            .unwrap_or(false);
        let overrides = if is_none && agent_models::can_disable_thinking(&config) {
            agent_models::ThinkingOverrides {
                is_thinking: Some(false),
                reasoning_effort: None,
            }
        } else if let Some(requested) = requested.filter(|_| !is_none) {
            agent_models::ThinkingOverrides {
                is_thinking: Some(true),
                reasoning_effort: Some(requested.to_string()),
            }
        } else {
            agent_models::ThinkingOverrides::default()
        };
        let runtime =
            agent_models::resolve_model_settings(&config, &overrides, context_length.as_deref());
        let image_input_mode = match agent_models::get_image_input_mode(Some(&config)) {
            agent_models::ImageInputMode::Omit => "omit",
            agent_models::ImageInputMode::Direct => "direct",
            agent_models::ImageInputMode::Relay => "relay",
        }
        .to_string();
        FfiModelSettings {
            provider,
            supports_tool_call: agent_models::is_model_tool_capable(&config),
            supports_images: config.supports_images != Some(false),
            supports_reasoning: config.supports_reasoning == Some(true),
            only_reasoning: config.only_reasoning == Some(true),
            is_thinking_forced: agent_models::is_thinking_forced(&config),
            can_toggle_thinking: agent_models::can_toggle_thinking(&config),
            is_thinking: runtime.is_thinking,
            reasoning_effort: runtime.reasoning_effort,
            max_input_tokens: config.max_input_tokens,
            max_output_tokens: agent_models::resolve_max_output_tokens(Some(&config), None, true),
            temperature: agent_models::resolve_model_temperature(&config, true),
            context_length: runtime.context_length,
            context_tokens: runtime.context_tokens,
            context_choices: context_resolution
                .choices
                .into_iter()
                .map(|choice| FfiContextWindowChoice {
                    label: choice.label,
                    tokens: choice.tokens,
                })
                .collect(),
            image_input_mode,
        }
    }

    /// 直接按还原规则计算 usageByCategory（系统提示词 + 工具 JSON 数组 + 历史条目 JSON 数组 + 当前上下文 token）。
    pub fn compute_usage_by_category(
        &self,
        system_prompt: String,
        tools_json: String,
        history_json: String,
        total_tokens: i64,
    ) -> Result<FfiUsageByCategory, AgentFfiError> {
        let tools: Vec<serde_json::Value> =
            serde_json::from_str(&tools_json).map_err(|error| AgentFfiError::Session {
                code: "E_USAGE_CONFIG".to_string(),
                detail: format!("tools_json 不是合法 JSON 数组：{error}"),
            })?;
        let history: Vec<serde_json::Value> =
            serde_json::from_str(&history_json).map_err(|error| AgentFfiError::Session {
                code: "E_USAGE_CONFIG".to_string(),
                detail: format!("history_json 不是合法 JSON 数组：{error}"),
            })?;
        Ok(usage_by_category_to_ffi(compute_usage_by_category(
            &system_prompt,
            &tools,
            &history,
            total_tokens,
        )))
    }

    /// 读取某会话当前的上下文用量快照（usageCache）。
    pub fn get_context_usage(&self, conversation_id: String) -> Option<FfiContextUsageSnapshot> {
        let cache = self
            .usage_cache
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        let entry = cache.get(&conversation_id)?;
        to_context_usage_snapshot(&conversation_id, entry).map(context_snapshot_to_ffi)
    }

    /// 清除某会话的上下文用量缓存。
    pub fn clear_context_usage(&self, conversation_id: String) {
        let mut cache = self
            .usage_cache
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        cache.clear(Some(&conversation_id));
    }

    /// 上下文窗口变化时清除缓存中的 contextSize，并返回剩余快照。
    pub fn reset_context_size(&self, conversation_id: String) -> Option<FfiContextUsageSnapshot> {
        let mut cache = self
            .usage_cache
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        cache.invalidate_context_size(&conversation_id, agent_protocol::now_millis());
        let entry = cache.get(&conversation_id)?;
        to_context_usage_snapshot(&conversation_id, entry).map(context_snapshot_to_ffi)
    }

    /// 读取某会话最近一条持久化的 context-usage 事实。
    pub fn get_persisted_context_usage(
        &self,
        conversation_id: String,
    ) -> Option<FfiPersistedContextUsage> {
        let conversation = self.store.load(&conversation_id)?;
        let fact = conversation.current_usage()?;
        Some(FfiPersistedContextUsage {
            context_tokens: fact.context_tokens,
            usage_by_category: usage_by_category_to_ffi(fact.usage_by_category),
        })
    }

    /// 基于当前会话历史、装配产物与模型配置构建 turn 用量快照（不写入缓存）。
    pub fn conversation_turn_usage(
        &self,
        conversation_id: String,
        context_used: i64,
        model_id: Option<String>,
    ) -> Result<Option<FfiTurnUsageSnapshot>, AgentFfiError> {
        let Some(conversation) = self.store.load(&conversation_id) else {
            return Ok(None);
        };
        if context_used < 0 {
            return Ok(None);
        }
        let model_id = model_id
            .as_deref()
            .map(|value| strip_custom_local_model_prefix(value.trim()).to_string())
            .filter(|id| !id.is_empty());
        let model_config = model_id
            .as_deref()
            .and_then(|id| self.custom_models.find_model(id).ok().flatten());
        let context_size = model_config
            .as_ref()
            .and_then(|model| agent_models::resolve_session_context_budget(None, model));
        // 优先使用当次实际请求的分类。旧历史缺少用量事实时才按当前模型能力估算。
        let category = conversation
            .current_usage()
            .filter(|fact| fact.context_tokens == context_used)
            .map(|fact| fact.usage_by_category)
            .unwrap_or_else(|| {
                let config = RuntimeConfig {
                    model_config,
                    ..Default::default()
                };
                let tools = tool_specs_to_values(config.available_tools(&self.artifact));
                let history =
                    runtime_messages_to_history_items(&conversation.into_active_messages());
                compute_usage_by_category(
                    &config.base_instructions(&self.artifact),
                    &tools,
                    &history,
                    context_used,
                )
            });
        Ok(Some(FfiTurnUsageSnapshot {
            context_tokens: context_used,
            context_size,
            model_id,
            usage_by_category: usage_by_category_to_ffi(category),
            updated_at_ms: agent_protocol::now_millis(),
        }))
    }

    /// 生成一个新的会话 ID（仅预分配 ID，不落盘；新建对话请用 `create_conversation`）。
    pub fn new_conversation_id(&self) -> String {
        self.store.new_conversation_id()
    }

    /// 启动会话：立即返回句柄；流式输出与错误经监听器回调。
    ///
    /// `conversation_id` 为已有会话时从其历史继续；为已预分配的草稿会话时视作新会话；
    /// 其余不存在的 ID 返回 `E_CONVERSATION_NOT_FOUND`（对齐 codex `thread/resume`）。
    /// 为空时由 Rust 预分配草稿会话（对齐 `thread/start`）。消息按完整提交点
    /// 增量写回存储，草稿会话在第一条消息写入时才落盘。
    pub fn start_session(
        &self,
        request: SessionRequest,
        listener: Arc<dyn FfiSessionListener>,
    ) -> Result<Arc<SessionHandle>, AgentFfiError> {
        self.start_with_input(request, ContextInput::default(), listener, None)
    }

    /// 仅触发压缩。命令和摘要均不写入可见聊天记录。
    pub fn compact_conversation(
        &self,
        mut request: SessionRequest,
        listener: Arc<dyn FfiSessionListener>,
    ) -> Result<Arc<SessionHandle>, AgentFfiError> {
        request.prompt = "/compact".into();
        self.start_session(request, listener)
    }

    /// 结构化附件与宿主上下文单独传入，不解析用户消息中的标记。
    pub fn start_session_with_context(
        &self,
        request: SessionRequest,
        context_json: String,
        listener: Arc<dyn FfiSessionListener>,
    ) -> Result<Arc<SessionHandle>, AgentFfiError> {
        self.start_with_input(request, ContextInput::parse(&context_json)?, listener, None)
    }

    /// Linux is an explicit host capability, never a flag parsed from chat content.
    pub fn start_linux_session(
        &self,
        request: SessionRequest,
        context_json: String,
        listener: Arc<dyn FfiSessionListener>,
        host: Arc<dyn FfiLinuxHost>,
    ) -> Result<Arc<SessionHandle>, AgentFfiError> {
        self.start_with_input(
            request,
            ContextInput::parse(&context_json)?,
            listener,
            Some(host),
        )
    }
}

impl AgentRuntime {
    fn start_with_input(
        &self,
        request: SessionRequest,
        input: ContextInput,
        listener: Arc<dyn FfiSessionListener>,
        host: Option<Arc<dyn FfiLinuxHost>>,
    ) -> Result<Arc<SessionHandle>, AgentFfiError> {
        let mut runtime_config = RuntimeConfig {
            protocol: request.protocol,
            api: request.api,
            base_url: request.base_url,
            api_key: request.api_key,
            model: request.model,
            reasoning_effort: request.reasoning_effort,
            model_config: None,
            tool_timeout_ms: None,
            ..Default::default()
        };
        let model_id = strip_custom_local_model_prefix(runtime_config.model.trim()).to_string();
        let model_config =
            self.custom_models
                .find_model(&model_id)
                .map_err(|error| AgentFfiError::Session {
                    code: "E_MODEL_CONFIG".to_string(),
                    detail: error.to_string(),
                })?;
        if let Some(config) = &model_config {
            if let Some(url) = config
                .url
                .as_deref()
                .map(str::trim)
                .filter(|value| !value.is_empty())
            {
                runtime_config.base_url = url.to_string();
            }
            if let Some(api_key) = config
                .api_key
                .as_deref()
                .map(str::trim)
                .filter(|value| !value.is_empty())
            {
                runtime_config.api_key = api_key.to_string();
            }
            runtime_config.model = config.id.clone();
            runtime_config.model_config = Some(config.clone());
            if let Some(settings) = &config.compaction {
                runtime_config.auto_compact_token_limit =
                    settings.token_limit(runtime_config.resolved_context_window());
                runtime_config
                    .compact_prompt
                    .clone_from(&settings.compact_prompt);
                runtime_config
                    .context_budget
                    .post_turn_compact_threshold_percent =
                    settings.post_turn_compact_threshold_percent;
            }
        } else {
            runtime_config.model = model_id;
        }
        input.apply(&mut runtime_config)?;
        check_session_ready(&self.artifact, &runtime_config).map_err(|error| {
            AgentFfiError::Session {
                code: error.code,
                detail: error.message,
            }
        })?;
        let provider = HttpProvider::shared(
            runtime_config.protocol.as_deref(),
            &runtime_config.base_url,
            &runtime_config.api_key,
            &runtime_config.model,
            self.http_client.clone(),
            RetryConfig::default(),
            self.runtime.handle().clone(),
        )
        .map_err(|error| AgentFfiError::Session {
            code: "E_MODEL_CONFIG".to_string(),
            detail: error.to_string(),
        })?
        .with_model_config(runtime_config.model_config.clone())
        .with_openai_api(runtime_config.api.as_deref())
        .map_err(|error| AgentFfiError::Session {
            code: "E_MODEL_CONFIG".to_string(),
            detail: error.to_string(),
        })?;

        let conversation_id = match request.conversation_id {
            Some(id) if !id.trim().is_empty() => {
                let id = id.trim().to_string();
                if !agent_history::validate_id(&id) {
                    return Err(AgentFfiError::Session {
                        code: "E_INVALID_CONVERSATION".to_string(),
                        detail: format!("非法的会话 ID：{id}"),
                    });
                }
                id
            }
            _ => self.store.new_conversation_id(),
        };
        let (turn, history) =
            self.store
                .begin_turn(&conversation_id)
                .ok_or_else(|| AgentFfiError::Session {
                    code: "E_CONVERSATION_NOT_FOUND".to_string(),
                    detail: format!("会话不存在：{conversation_id}"),
                })?;
        // 预算和模型历史来自同一次加锁读取。
        if let Some(budget) = turn.initial_budget {
            runtime_config.initial_context_tokens = Some(budget.active_tokens);
            runtime_config.initial_context_message_count = Some(budget.message_count);
            runtime_config.initial_prefill_input_tokens = budget.prefill_input_tokens;
        }

        let mut artifact = Arc::clone(&self.artifact);
        let mut registry = Arc::clone(&self.registry);
        let linux = host.map(|host| Arc::new(linux::LinuxTool(host)));
        if let Some(tool) = &linux {
            tool.attach(&mut artifact, &mut registry);
        }
        let store = Arc::clone(&self.store);
        let usage_cache = Arc::clone(&self.usage_cache);
        let cancel = agent_core::CancelToken::new();
        let handle = Arc::new(SessionHandle {
            cancel: cancel.clone(),
            conversation_id: conversation_id.clone(),
        });
        let prompt = request.prompt;

        self.runtime.spawn_blocking(move || {
            let adapter = FfiListenerAdapter {
                listener: Arc::clone(&listener),
                linux,
                cancel: cancel.clone(),
            };
            let observer = FfiObserver {
                rounds: Mutex::default(),
                listener: Arc::clone(&listener),
            };
            let sink = FfiHistorySink {
                store: Arc::clone(&store),
                turn,
                usage_cache: Arc::clone(&usage_cache),
                save_error: Mutex::new(None),
            };
            let outcome = run_session_with_history_persisting(
                &artifact,
                &registry,
                &provider,
                &runtime_config,
                history,
                &prompt,
                &adapter,
                Some(&observer),
                &cancel,
                &sink,
            );
            let mut context_snapshot = None;
            let mut save_error = sink.take_error();
            if let Some(latest) = outcome.latest_usage.filter(|_| save_error.is_none()) {
                let used = i64::try_from(latest.prompt_tokens).unwrap_or(i64::MAX);
                let input = &outcome.messages[..outcome.usage_message_count];
                let tools = &artifact.runtime.tools[..outcome.usage_tool_count];
                let mut incremental_cache = create_incremental_usage_by_category_cache(
                    conversation_id.clone(),
                    None,
                    &input[0].content[..outcome.usage_system_bytes],
                    &tool_specs_to_values(tools),
                );
                // 分类统计要覆盖本轮最终回答，否则“对话消息”会漏掉刚生成的内容，
                // 与持久化历史及 conversation_turn_usage 的回退统计不一致。
                let history_items = runtime_messages_to_history_items(&outcome.messages);
                let category = measure_incremental_usage_by_category(
                    &mut incremental_cache,
                    &history_items,
                    used,
                );
                let context_size = runtime_config.resolved_context_window();
                let now = agent_protocol::now_millis();
                let update = UsageUpdate {
                    input_tokens: Some(used),
                    output_tokens: Some(0),
                    last_tokens: Some(used),
                    context_size,
                    usage_by_category: Some(category),
                    ..Default::default()
                };
                let sequence = CONTEXT_USAGE_FACT_SEQUENCE.fetch_add(1, Ordering::SeqCst);
                let fact = agent_history::ContextUsageFact {
                    id: format!("context-usage-{now}-{sequence}"),
                    parent_id: None,
                    timestamp: now,
                    context_tokens: used,
                    usage_by_category: category,
                    budget: Some(agent_history::ContextBudgetSnapshot {
                        active_tokens: i64::try_from(latest.total()).unwrap_or(i64::MAX),
                        prefill_input_tokens: outcome.prefill_input_tokens,
                        // 请求含 system，落盘时去掉 system 并追加 assistant。
                        message_count: outcome.usage_message_count.min(outcome.messages.len() - 1),
                    }),
                };
                // 删除先从 store 注销代次，再清缓存。持有缓存锁期间验证代次，
                // 可避免已经删除的回合通过迟到的 usage 回调重新建立快照。
                let mut cache = usage_cache
                    .lock()
                    .unwrap_or_else(|error| error.into_inner());
                if let Err(error) = store.append_turn_usage(&sink.turn, fact) {
                    save_error.get_or_insert(error);
                } else {
                    cache.invalidate_context_size(&conversation_id, now);
                    let entry = cache.update(&conversation_id, &update, now);
                    context_snapshot = to_context_usage_snapshot(&conversation_id, &entry)
                        .map(context_snapshot_to_ffi);
                }
            } else if let Err(error) = store.finish_turn(&sink.turn) {
                save_error.get_or_insert(error);
            }
            if let Some(snapshot) = &context_snapshot {
                listener.on_context_usage(snapshot.clone());
            }
            match (outcome.result, save_error) {
                (Ok(()), None) => {}
                (Ok(()), Some(error)) => listener.on_error("E_CONVERSATION_SAVE".into(), error),
                (Err(error), _) if error.code == "E_CONVERSATION_SAVE" => {
                    listener.on_error(error.code, error.message)
                }
                (Err(error), None) => listener.on_error(error.code, error.message),
                (Err(error), Some(save)) => listener.on_error(
                    error.code,
                    format!("{}\n会话保存失败：{save}", error.message),
                ),
            }
            listener.on_finished();
        });

        Ok(handle)
    }
}

fn message_to_ffi(message: agent_protocol::Message) -> FfiMessage {
    let role = match message.role {
        agent_protocol::Role::User => FfiRole::User,
        agent_protocol::Role::Assistant => FfiRole::Assistant,
        agent_protocol::Role::Tool => FfiRole::Tool,
        agent_protocol::Role::System => FfiRole::User,
    };
    FfiMessage {
        role,
        content: message.content,
        tool_calls: message
            .tool_calls
            .into_iter()
            .map(|call| FfiToolCall {
                id: call.id,
                name: call.name,
                arguments: call.arguments,
            })
            .collect(),
        tool_call_id: message.tool_call_id,
        tool_is_error: message.tool_is_error,
        tool_truncated: message.tool_truncated,
        reasoning_content: message.reasoning_content,
    }
}

fn local_custom_models_to_ffi(response: LocalCustomModels) -> FfiLocalCustomModels {
    let models_json = serde_json::to_string(&response.models).unwrap_or_else(|_| "[]".to_string());
    FfiLocalCustomModels {
        models_json,
        available_models: response.available_models.unwrap_or_default(),
        path: response.path,
    }
}

fn conversation_to_ffi(mut conversation: Conversation) -> FfiConversation {
    // 模型的语法查询在协议历史中保留。聊天记录和流式回调都只展示业务工具。
    let mut internal = BTreeSet::new();
    conversation
        .messages
        .retain_mut(|message| match message.role {
            agent_protocol::Role::System => false,
            agent_protocol::Role::User => {
                message.context.kind == agent_protocol::ContextKind::Ordinary
            }
            agent_protocol::Role::Assistant => {
                internal.clear();
                message.tool_calls.retain(|call| {
                    if call.name == UI_REFERENCE {
                        internal.insert(call.id.clone());
                        return false;
                    }
                    true
                });
                !message.content.is_empty()
                    || !message.tool_calls.is_empty()
                    || message.reasoning_content.is_some()
            }
            agent_protocol::Role::Tool => {
                !message.is_standalone_tool_output()
                    && !message
                        .tool_call_id
                        .as_ref()
                        .is_some_and(|id| internal.contains(id))
            }
        });
    FfiConversation {
        id: conversation.id,
        title: conversation.title,
        updated_at_ms: conversation.updated_at_ms,
        messages: conversation
            .messages
            .into_iter()
            .map(message_to_ffi)
            .collect(),
    }
}

fn usage_by_category_to_ffi(value: UsageByCategory) -> FfiUsageByCategory {
    FfiUsageByCategory {
        system_prompt: value.system_prompt,
        conversation: value.conversation,
        tools: value.tools,
        mcp: value.mcp,
        skills: value.skills,
        version: value.version,
    }
}

fn context_snapshot_to_ffi(snapshot: ContextUsageSnapshot) -> FfiContextUsageSnapshot {
    FfiContextUsageSnapshot {
        conversation_id: snapshot.conversation_id,
        last_tokens: snapshot.last_tokens,
        context_size: snapshot.context_size,
        usage_by_category: snapshot.usage_by_category.map(usage_by_category_to_ffi),
    }
}

static CONTEXT_USAGE_FACT_SEQUENCE: AtomicU64 = AtomicU64::new(0);

fn create_runtime(bytes: &[u8], storage_dir: PathBuf) -> Result<Arc<AgentRuntime>, AgentFfiError> {
    let runtime = AgentRuntime::from_bytes(bytes, storage_dir)?;
    Ok(Arc::new(runtime))
}

impl AgentRuntime {
    fn from_bytes(bytes: &[u8], storage_dir: PathBuf) -> Result<AgentRuntime, AgentFfiError> {
        let artifact = verify_artifact(bytes).map_err(|error| AgentFfiError::Init {
            code: error.code,
            detail: error.message,
        })?;

        let registry = explicit_registry();
        verify_registry_consistency(
            generated::GENERATED_TOOL_MODULE_IDS,
            &registry.registered_module_ids(),
        )
        .map_err(|message| AgentFfiError::Init {
            code: "E_REGISTRY_MISMATCH".to_string(),
            detail: message,
        })?;

        registry
            .validate_tools(&artifact.runtime.tools)
            .map_err(|error| AgentFfiError::Init {
                code: error.code,
                detail: error.message,
            })?;

        // 回环稳定性：内嵌产物字节必须等于解析后按同一规范化规则再序列化的字节。
        if artifact.canonical_bytes() != bytes {
            return Err(AgentFfiError::Init {
                code: "E_ARTIFACT_FORMAT".to_string(),
                detail: "产物字节与规范化再序列化结果不一致".to_string(),
            });
        }

        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .thread_name("agent-runtime")
            .enable_all()
            .build()
            .map_err(|error| AgentFfiError::Init {
                code: "E_RUNTIME".to_string(),
                detail: format!("创建异步运行时失败：{error}"),
            })?;
        let http_client = HttpClient::with_config(HttpConfig::default()).map_err(|error| {
            AgentFfiError::Init {
                code: "E_TRANSPORT".to_string(),
                detail: format!("创建 HTTP 客户端失败：{error}"),
            }
        })?;
        let custom_models =
            LocalCustomModelStore::new(local_custom_models_file_path(&storage_dir, false));
        let store = ConversationStore::new(storage_dir.join("conversations")).map_err(|error| {
            AgentFfiError::Init {
                code: "E_HISTORY_STORAGE".to_string(),
                detail: error,
            }
        })?;

        Ok(AgentRuntime {
            artifact: Arc::new(artifact),
            registry: Arc::new(registry),
            runtime,
            http_client,
            store: Arc::new(store),
            custom_models,
            usage_cache: Arc::new(Mutex::new(UsageCache::new())),
        })
    }
}

/// 显式注册表（组合根）：以 feature 条件注册各 Tool 模块，不使用链接期自动注册。
fn explicit_registry() -> ToolRegistry {
    let mut registry = ToolRegistry::new();
    #[cfg(feature = "tool-echo")]
    registry.register_module("tool-echo", tool_echo::tool_handlers());
    #[cfg(feature = "ui-openui")]
    registry.register_module("ui-openui", vec![Arc::new(agent_core::tool::UiReference)]);
    registry
}

/// 注册一致性守护：生成注册表标识集合必须与显式注册集合相等。
fn verify_registry_consistency(generated: &[&str], explicit: &[String]) -> Result<(), String> {
    let generated_set: BTreeSet<&str> = generated.iter().copied().collect();
    let explicit_set: BTreeSet<&str> = explicit.iter().map(String::as_str).collect();
    if generated_set == explicit_set {
        Ok(())
    } else {
        Err(format!(
            "生成注册表集合 {:?} 与显式注册集合 {:?} 不一致",
            generated_set, explicit_set
        ))
    }
}

fn build_preview(artifact: &Artifact) -> AssemblyPreview {
    let instructions = RuntimeConfig::default().base_instructions(artifact);
    let prompt_char_count = instructions.chars().count() as u32;
    AssemblyPreview {
        fingerprint: artifact.fingerprint.clone(),
        format_version: artifact.format_version,
        assembler_version: artifact.assembler_version.clone(),
        modules: artifact
            .modules
            .iter()
            .map(|module| ModuleInfo {
                id: module.id.clone(),
                version: module.version.clone(),
            })
            .collect(),
        prompt: instructions.to_string(),
        tools: artifact
            .runtime
            .tools
            .iter()
            .map(|tool| ToolInfo {
                name: tool.name.clone(),
                description: tool.description.clone(),
                parameters_json: tool.parameters.canonical_string(),
            })
            .collect(),
        permissions: artifact.runtime.permissions.clone(),
        token_estimate: agent_runtime::estimate_tokens(&instructions) as u32,
        prompt_char_count,
        has_model: artifact.runtime.model_decl.is_some(),
        model_protocols: artifact
            .runtime
            .model_decl
            .as_ref()
            .map(|model| model.protocols.clone())
            .unwrap_or_default(),
        model_credential: artifact
            .runtime
            .model_decl
            .as_ref()
            .map(|model| model.credential.clone()),
        require_final_answer: artifact.runtime.loop_decl.require_final_answer,
    }
}

#[cfg(test)]
mod tests {
    mod compaction;
    mod linux_session;

    use super::*;
    use agent_runtime::BASE_INSTRUCTIONS;

    fn temp_storage(tag: &str) -> PathBuf {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|duration| duration.as_nanos())
            .unwrap_or(0);
        let dir =
            std::env::temp_dir().join(format!("agent-ffi-{tag}-{}-{nanos}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        dir
    }

    #[test]
    fn embedded_artifact_verifies_and_round_trips() {
        let runtime = AgentRuntime::new(temp_storage("embedded").to_string_lossy().to_string())
            .expect("内嵌产物必须通过初始化校验");
        let artifact = verify_artifact(EMBEDDED_ARTIFACT).unwrap();
        assert_eq!(
            artifact.canonical_bytes(),
            EMBEDDED_ARTIFACT,
            "产物字节回环必须逐字节相等"
        );
        assert_eq!(runtime.preview().format_version, agent_core::FORMAT_VERSION);
        assert!(artifact.verify_fingerprint().is_ok());
    }

    #[test]
    fn tampered_artifact_is_rejected() {
        // 篡改提示词但未更新指纹 → 初始化必须拒绝服务。
        let text = std::str::from_utf8(EMBEDDED_ARTIFACT).unwrap().to_string();
        let tampered = text.replacen("## 循环协议", "被篡改协议", 1);
        assert_ne!(tampered, text);
        let error = AgentRuntime::from_bytes(tampered.as_bytes(), temp_storage("tamper"))
            .err()
            .unwrap();
        match error {
            AgentFfiError::Init { code, .. } => assert_eq!(code, "E_ARTIFACT_FINGERPRINT"),
            other => panic!("期望指纹错误，实际 {other:?}"),
        }
    }

    #[test]
    fn unsupported_format_version_is_rejected() {
        let artifact = verify_artifact(EMBEDDED_ARTIFACT).unwrap();
        let mut changed = artifact.clone();
        changed.format_version = 99;
        changed = changed.finalize();
        let bytes = changed.canonical_bytes();
        let error = AgentRuntime::from_bytes(&bytes, temp_storage("format"))
            .err()
            .unwrap();
        match error {
            AgentFfiError::Init { code, .. } => assert_eq!(code, "E_ARTIFACT_FORMAT"),
            other => panic!("期望格式版本错误，实际 {other:?}"),
        }
    }

    #[test]
    fn registry_consistency_reports_mismatch() {
        assert!(verify_registry_consistency(&["tool-echo"], &["tool-echo".to_string()]).is_ok());
        // 负例：故意遗漏一个注册项必须报错。
        assert!(
            verify_registry_consistency(&["tool-echo", "tool-extra"], &["tool-echo".to_string()])
                .is_err()
        );
        assert!(verify_registry_consistency(&[], &["tool-echo".to_string()]).is_err());
    }

    #[test]
    fn generated_registry_matches_explicit_registration() {
        let registry = explicit_registry();
        verify_registry_consistency(
            generated::GENERATED_TOOL_MODULE_IDS,
            &registry.registered_module_ids(),
        )
        .expect("默认构建下生成注册表与显式注册必须一致");
        // 回显与内置语法查询均需绑定处理器。
        let artifact = verify_artifact(EMBEDDED_ARTIFACT).unwrap();
        assert!(
            artifact
                .modules
                .iter()
                .any(|module| module.id == "loop-react")
        );
        assert!(
            artifact
                .modules
                .iter()
                .any(|module| module.id == "tool-echo")
        );
        assert!(
            artifact
                .modules
                .iter()
                .any(|module| module.id == "model-chat")
        );
        assert!(
            artifact.runtime.model_decl.is_some(),
            "默认组合包含 Model 模块以提供对话能力"
        );
        for tool in &artifact.runtime.tools {
            assert!(registry.handler(&tool.name).is_some());
        }
    }

    #[test]
    fn preview_uses_base_instructions_and_missing_model_reports_structured_error() {
        let runtime =
            AgentRuntime::new(temp_storage("preview").to_string_lossy().to_string()).unwrap();
        let preview = runtime.preview();
        assert_eq!(preview.prompt, BASE_INSTRUCTIONS);
        assert!(!preview.prompt.contains("openui-lang"));
        assert_eq!(preview.modules.len(), 4);
        assert!(preview.require_final_answer);
        assert_eq!(preview.tools.len(), 2);
        assert_eq!(preview.tools[1].name, UI_REFERENCE);
        assert!(preview.permissions.is_empty());
        assert!(preview.has_model);
        assert_eq!(
            preview.model_protocols,
            vec![
                "openai".to_string(),
                "anthropic".to_string(),
                "gemini".to_string()
            ]
        );
        assert!(preview.token_estimate > 0);

        // 不含 Model 模块的组合必须返回结构化错误，不静默失败。
        let mut no_model_artifact = verify_artifact(EMBEDDED_ARTIFACT).unwrap();
        no_model_artifact.runtime.model_decl = None;
        let no_model_artifact = no_model_artifact.finalize();
        let no_model_runtime = AgentRuntime::from_bytes(
            &no_model_artifact.canonical_bytes(),
            temp_storage("nomodel"),
        )
        .unwrap();
        let listener = Arc::new(NoopListener);
        let request = SessionRequest {
            prompt: "你好".to_string(),
            conversation_id: None,
            protocol: Some("openai".to_string()),
            api: None,
            base_url: "https://example.com/v1".to_string(),
            api_key: "sk-test".to_string(),
            model: "demo".to_string(),
            reasoning_effort: None,
        };
        let error = match no_model_runtime.start_session(request, listener) {
            Ok(_) => panic!("不含 Model 模块的组合，启动会话必须返回结构化错误"),
            Err(error) => error,
        };
        match error {
            AgentFfiError::Session { code, .. } => assert_eq!(code, "E_NO_MODEL"),
            other => panic!("期望 E_NO_MODEL，实际 {other:?}"),
        }
    }

    struct NoopListener;

    impl FfiSessionListener for NoopListener {
        fn on_delta(&self, _kind: FfiDeltaKind, _text: String) {}
        fn on_tool_call(&self, _call_id: String, _name: String, _arguments: String) {}
        fn on_tool_result(
            &self,
            _call_id: String,
            _name: String,
            _output: String,
            _truncated: bool,
            _is_error: bool,
        ) {
        }
        fn on_error(&self, _code: String, _message: String) {}
        fn on_finished(&self) {}
        fn on_turn_metrics(&self, _metrics: FfiTurnMetrics) {}
        fn on_context_usage(&self, _snapshot: FfiContextUsageSnapshot) {}
        fn on_pin_request(&self, _: bool, _: Vec<FfiPinChoice>, _: Arc<FfiPinDecision>) {}
        fn on_compaction(&self, _event: FfiCompactionEvent) {}
        fn on_retry(&self, _attempt: u32, _delay_ms: u64, _layer: String) {}
    }

    #[derive(Debug)]
    #[allow(dead_code)]
    enum SessionEvent {
        Delta(FfiDeltaKind, String),
        ToolCall(String, String, String),
        ToolResult {
            call_id: String,
            name: String,
            output: String,
            truncated: bool,
            is_error: bool,
        },
        Error(String, String),
        Finished,
        TurnMetrics(FfiTurnMetrics),
        ContextUsage(FfiContextUsageSnapshot),
        PinRequest(bool, Vec<FfiPinChoice>),
        Compaction(FfiCompactionEvent),
        Retry(u32, u64, String),
    }

    struct ChannelListener {
        sender: std::sync::mpsc::Sender<SessionEvent>,
    }

    impl FfiSessionListener for ChannelListener {
        fn on_delta(&self, kind: FfiDeltaKind, text: String) {
            let _ = self.sender.send(SessionEvent::Delta(kind, text));
        }

        fn on_tool_call(&self, call_id: String, name: String, arguments: String) {
            let _ = self
                .sender
                .send(SessionEvent::ToolCall(call_id, name, arguments));
        }

        fn on_tool_result(
            &self,
            call_id: String,
            name: String,
            output: String,
            truncated: bool,
            is_error: bool,
        ) {
            let _ = self.sender.send(SessionEvent::ToolResult {
                call_id,
                name,
                output,
                truncated,
                is_error,
            });
        }

        fn on_error(&self, code: String, message: String) {
            let _ = self.sender.send(SessionEvent::Error(code, message));
        }

        fn on_finished(&self) {
            let _ = self.sender.send(SessionEvent::Finished);
        }

        fn on_turn_metrics(&self, metrics: FfiTurnMetrics) {
            let _ = self.sender.send(SessionEvent::TurnMetrics(metrics));
        }

        fn on_context_usage(&self, snapshot: FfiContextUsageSnapshot) {
            let _ = self.sender.send(SessionEvent::ContextUsage(snapshot));
        }

        fn on_pin_request(
            &self,
            manual: bool,
            choices: Vec<FfiPinChoice>,
            decision: Arc<FfiPinDecision>,
        ) {
            let _ = self.sender.send(SessionEvent::PinRequest(manual, choices));
            decision.submit(None);
        }

        fn on_compaction(&self, event: FfiCompactionEvent) {
            let _ = self.sender.send(SessionEvent::Compaction(event));
        }

        fn on_retry(&self, attempt: u32, delay_ms: u64, layer: String) {
            let _ = self
                .sender
                .send(SessionEvent::Retry(attempt, delay_ms, layer));
        }
    }

    #[test]
    fn conversations_are_created_persisted_and_missing_ids_are_rejected() {
        let runtime =
            AgentRuntime::new(temp_storage("history").to_string_lossy().to_string()).unwrap();
        let created = runtime.create_conversation();
        assert_eq!(created.title, "新对话");
        assert!(created.messages.is_empty());

        let summaries = runtime.list_conversations();
        assert!(
            summaries.is_empty(),
            "空白草稿会话不应进入历史列表：{summaries:?}"
        );

        let listener = Arc::new(NoopListener);
        let request = |conversation_id: Option<String>| SessionRequest {
            prompt: "你好".to_string(),
            conversation_id,
            protocol: Some("openai".to_string()),
            api: None,
            base_url: "https://example.com/v1".to_string(),
            api_key: "sk-test".to_string(),
            model: "demo".to_string(),
            reasoning_effort: None,
        };
        let error = match runtime
            .start_session(request(Some("missing_conv".to_string())), listener.clone())
        {
            Ok(_) => panic!("不存在的会话 ID 必须拒绝，不能悄悄新建"),
            Err(error) => error,
        };
        match error {
            AgentFfiError::Session { code, .. } => assert_eq!(code, "E_CONVERSATION_NOT_FOUND"),
            other => panic!("期望 E_CONVERSATION_NOT_FOUND，实际 {other:?}"),
        }
        let error = match runtime.start_session(request(Some("../evil".to_string())), listener) {
            Ok(_) => panic!("非法会话 ID 必须拒绝"),
            Err(error) => error,
        };
        match error {
            AgentFfiError::Session { code, .. } => assert_eq!(code, "E_INVALID_CONVERSATION"),
            other => panic!("期望 E_INVALID_CONVERSATION，实际 {other:?}"),
        }
        assert!(runtime.list_conversations().is_empty());
        assert!(runtime.delete_conversation(created.id));
        assert!(runtime.list_conversations().is_empty());
    }

    #[test]
    fn reasoning_effort_table_comes_from_rust_provider_mapping() {
        let runtime =
            AgentRuntime::new(temp_storage("effort").to_string_lossy().to_string()).unwrap();
        let deepseek = runtime.reasoning_effort_table(
            "openai".to_string(),
            "https://api.deepseek.com".to_string(),
            "deepseek-flash".to_string(),
        );
        assert_eq!(deepseek.provider, "deepseek");
        assert_eq!(deepseek.default_value, "high");
        let values: Vec<&str> = deepseek.options.iter().map(|o| o.value.as_str()).collect();
        assert_eq!(values, vec!["none", "low", "high", "max"]);

        let custom = runtime.reasoning_effort_table(
            "openai".to_string(),
            "https://gateway.example.com/v1".to_string(),
            "custom-model".to_string(),
        );
        assert!(custom.options.is_empty());
    }

    #[test]
    fn local_custom_models_crud_and_reasoning_table_follow_model_capabilities() {
        let storage = temp_storage("custom-models");
        let runtime = AgentRuntime::new(storage.to_string_lossy().to_string()).unwrap();
        let path = runtime.local_custom_models_path();
        assert!(
            path.ends_with(".codebuddy\\models.json") || path.ends_with(".codebuddy/models.json")
        );
        assert!(runtime.list_local_custom_models().unwrap().models_json == "[]");

        let saved = runtime
            .save_local_custom_model(
                serde_json::json!({
                    "id": "my-model",
                    "name": "My Model",
                    "url": "https://gateway.example.com/v1",
                    "apiKey": "sk-custom",
                    "maxInputTokens": 128000,
                    "maxOutputTokens": 8192,
                    "temperature": 0.5,
                    "supportsToolCall": false,
                    "supportsImages": false,
                    "supportsReasoning": true,
                    "reasoning": {
                        "defaultEffort": "high",
                        "supportedEfforts": ["low", "high", "max"]
                    },
                    "contextWindow": {"supportedLengths": [32000, 128000], "defaultLength": 128000}
                })
                .to_string(),
                None,
                None,
            )
            .unwrap();
        assert_eq!(saved.path, path);
        let models: Vec<serde_json::Value> = serde_json::from_str(&saved.models_json).unwrap();
        assert_eq!(models.len(), 1);
        assert_eq!(models[0]["id"], "my-model");
        assert_eq!(models[0]["supportsToolCall"], false);
        assert_eq!(models[0]["temperature"], 0.5);

        let settings = runtime.model_runtime_settings(
            "openai".to_string(),
            "https://gateway.example.com/v1".to_string(),
            "my-model".to_string(),
            Some("max".to_string()),
            Some("32K".to_string()),
        );
        assert_eq!(settings.provider, "generic");
        assert!(!settings.supports_tool_call);
        assert!(!settings.supports_images);
        assert!(settings.supports_reasoning);
        assert!(settings.is_thinking);
        assert_eq!(settings.reasoning_effort.as_deref(), Some("max"));
        assert_eq!(settings.max_input_tokens, Some(128000));
        assert_eq!(settings.max_output_tokens, Some(8192));
        assert_eq!(settings.temperature, Some(0.5));
        assert_eq!(settings.context_length.as_deref(), Some("32K"));
        assert_eq!(settings.context_tokens, Some(32000));
        let choices: Vec<&str> = settings
            .context_choices
            .iter()
            .map(|choice| choice.label.as_str())
            .collect();
        assert_eq!(choices, vec!["32K", "128K"]);
        assert_eq!(settings.image_input_mode, "omit");

        // 档位表改为读取模型配置：supportedEfforts 生效。
        let table = runtime.reasoning_effort_table(
            "openai".to_string(),
            "https://gateway.example.com/v1".to_string(),
            "my-model".to_string(),
        );
        assert_eq!(table.default_value, "high");
        let values: Vec<&str> = table.options.iter().map(|o| o.value.as_str()).collect();
        assert_eq!(values, vec!["low", "high", "max"]);

        // supportsReasoning=false 的模型不提供档位。
        runtime
            .save_local_custom_model(
                serde_json::json!({"id": "plain-model", "supportsReasoning": false}).to_string(),
                None,
                None,
            )
            .unwrap();
        let plain = runtime.reasoning_effort_table(
            "openai".to_string(),
            "https://api.deepseek.com".to_string(),
            "plain-model".to_string(),
        );
        assert!(plain.options.is_empty());

        let deleted = runtime
            .delete_local_custom_model("my-model".to_string())
            .unwrap();
        let models: Vec<serde_json::Value> = serde_json::from_str(&deleted.models_json).unwrap();
        assert_eq!(models.len(), 1);
        assert_eq!(models[0]["id"], "plain-model");
    }

    #[test]
    fn deleting_conversation_clears_context_usage_cache() {
        let runtime =
            AgentRuntime::new(temp_storage("delete-usage").to_string_lossy().to_string()).unwrap();
        let created = runtime.create_conversation();
        runtime
            .store
            .save_messages(&created.id, vec![agent_protocol::Message::user("你好")])
            .unwrap();
        {
            let mut cache = runtime
                .usage_cache
                .lock()
                .unwrap_or_else(|error| error.into_inner());
            cache.update(
                &created.id,
                &UsageUpdate {
                    input_tokens: Some(120),
                    output_tokens: Some(0),
                    last_tokens: Some(120),
                    context_size: Some(128_000),
                    usage_by_category: Some(UsageByCategory {
                        system_prompt: 10,
                        conversation: 50,
                        tools: 60,
                        mcp: 0,
                        skills: 0,
                        version: 1,
                    }),
                    ..Default::default()
                },
                1,
            );
        }
        assert!(runtime.get_context_usage(created.id.clone()).is_some());
        assert!(runtime.delete_conversation(created.id.clone()));
        assert!(
            runtime.get_context_usage(created.id.clone()).is_none(),
            "删除会话后不得再返回该会话的上下文用量快照"
        );
        assert!(runtime.store.load(&created.id).is_none());
    }

    #[test]
    fn reasoning_effort_table_keeps_explicit_none_for_configurable_models() {
        let runtime =
            AgentRuntime::new(temp_storage("effort-none").to_string_lossy().to_string()).unwrap();
        runtime
            .save_local_custom_model(
                serde_json::json!({
                    "id": "none-model",
                    "supportsReasoning": true,
                    "reasoning": {
                        "defaultEffort": "low",
                        "supportedEfforts": ["none", "low", "high", "max"],
                        "canDisableThinking": true
                    }
                })
                .to_string(),
                None,
                None,
            )
            .unwrap();
        let table = runtime.reasoning_effort_table(
            "openai".to_string(),
            "https://api.deepseek.com".to_string(),
            "none-model".to_string(),
        );
        let values: Vec<&str> = table.options.iter().map(|o| o.value.as_str()).collect();
        assert_eq!(values, vec!["none", "low", "high", "max"]);
        assert_eq!(table.default_value, "low");

        let settings = runtime.model_runtime_settings(
            "openai".to_string(),
            "https://api.deepseek.com".to_string(),
            "none-model".to_string(),
            Some("none".to_string()),
            None,
        );
        assert!(!settings.is_thinking);
        assert_eq!(settings.reasoning_effort, None);
    }

    #[test]
    fn ffi_usage_by_category_rule_and_validation() {
        let runtime =
            AgentRuntime::new(temp_storage("usage-api").to_string_lossy().to_string()).unwrap();
        let usage = runtime
            .compute_usage_by_category(
                "系统提示".to_string(),
                "[]".to_string(),
                "[]".to_string(),
                100,
            )
            .unwrap();
        assert_eq!(usage.version, 1);
        assert_eq!(usage.system_prompt, 100);
        assert_eq!(usage.conversation, 0);
        let empty = runtime
            .compute_usage_by_category(String::new(), "[]".to_string(), "[]".to_string(), 42)
            .unwrap();
        assert_eq!(empty.conversation, 42);

        let error = runtime
            .compute_usage_by_category(String::new(), "not-json".to_string(), "[]".to_string(), 1)
            .unwrap_err();
        match error {
            AgentFfiError::Session { code, .. } => assert_eq!(code, "E_USAGE_CONFIG"),
            other => panic!("期望 E_USAGE_CONFIG，实际 {other:?}"),
        }
    }

    /// FFI 冒烟：用本地假模型服务跑通会话启动 → 流式输出 → 工具调用 → 隔离结果 → 最终回答。
    #[test]
    fn session_streams_tool_call_and_final_answer_end_to_end() {
        check_tool_session(false, false);
    }

    #[test]
    fn component_lookup_is_internal_in_both_live_and_restored_chat() {
        check_tool_session(true, false);
    }

    #[test]
    fn cancelling_partial_reply_restores_only_committed_tool_group_after_restart() {
        check_tool_session(false, true);
    }

    fn check_tool_session(include_lookup: bool, cancel_reply: bool) {
        use std::io::{Read, Write};
        use std::net::TcpListener;
        use std::sync::Mutex;

        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let requests: Arc<Mutex<Vec<String>>> = Arc::new(Mutex::new(Vec::new()));
        let requests_for_server = Arc::clone(&requests);
        let (release, wait_for_cancel) = std::sync::mpsc::channel::<()>();
        let server = std::thread::spawn(move || {
            let responses = [
                concat!(
                    "data: {\"choices\":[{\"delta\":{\"reasoning_content\":\"先想一想\"}}]}\n\n",
                    "data: {\"choices\":[{\"delta\":{\"content\":\"我先调用回显工具\"}}]}\n\n",
                    "data: {\"choices\":[{\"delta\":{\"tool_calls\":[{\"index\":0,\"id\":\"call_1\",\"type\":\"function\",\"function\":{\"name\":\"echo\",\"arguments\":\"{\\\"text\\\":\\\"hello tool\\\"}\"}}]}}]}\n\n",
                    "data: {\"choices\":[{\"delta\":{},\"finish_reason\":\"tool_calls\"}]}\n\n",
                    "data: [DONE]\n\n"
                ),
                concat!(
                    "data: {\"choices\":[{\"delta\":{\"content\":\"回显完成\"}}]}\n\n",
                    "data: {\"choices\":[{\"delta\":{},\"finish_reason\":\"stop\"}]}\n\n",
                    "data: {\"choices\":[],\"usage\":{\"prompt_tokens\":10,\"completion_tokens\":5}}\n\n",
                    "data: [DONE]\n\n"
                ),
            ];
            for (i, body) in responses.into_iter().enumerate() {
                let mut body = body.to_string();
                if cancel_reply && i == 1 {
                    body = "data: {\"choices\":[{\"delta\":{\"content\":\"未完成\"}}]}\n\n".into();
                }
                if include_lookup && i == 0 {
                    let lookup = serde_json::json!({
                        "choices": [{"delta": {"tool_calls": [{"index":1,"id":"doc_1","type":"function",
                            "function":{"name":UI_REFERENCE,"arguments":"{}"}}]}}]
                    });
                    let finish = body.find("data: {\"choices\":[{\"delta\":{}").unwrap();
                    body.insert_str(finish, &format!("data: {lookup}\n\n"));
                }
                let (mut stream, _) = listener.accept().unwrap();
                let mut buffer = Vec::new();
                let mut chunk = [0u8; 4096];
                let header_end;
                loop {
                    let count = stream.read(&mut chunk).unwrap();
                    if count == 0 {
                        return;
                    }
                    buffer.extend_from_slice(&chunk[..count]);
                    if let Some(position) =
                        buffer.windows(4).position(|window| window == b"\r\n\r\n")
                    {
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
                let body_text = String::from_utf8_lossy(&buffer[header_end..]).to_string();
                requests_for_server.lock().unwrap().push(body_text);
                let response = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nConnection: close\r\n\r\n{body}"
                );
                let _ = stream.write_all(response.as_bytes());
                let _ = stream.flush();
                if cancel_reply && i == 1 {
                    // 保持连接打开，确保取消由宿主触发，而非服务端 EOF。
                    let _ = wait_for_cancel.recv_timeout(std::time::Duration::from_secs(15));
                }
            }
        });

        let storage = temp_storage("e2e");
        let runtime = AgentRuntime::from_bytes(EMBEDDED_ARTIFACT, storage.clone()).unwrap();
        let conversation_id = runtime.store.new_conversation_id();
        runtime
            .store
            .save_messages(
                &conversation_id,
                vec![
                    agent_protocol::Message::user("之前的问题"),
                    agent_protocol::Message::assistant("之前的回答"),
                ],
            )
            .unwrap();
        let (sender, receiver) = std::sync::mpsc::channel();
        let session_listener = Arc::new(ChannelListener {
            sender: sender.clone(),
        });
        let request = SessionRequest {
            prompt: "调用 echo 工具".to_string(),
            conversation_id: Some(conversation_id.clone()),
            protocol: Some("openai".to_string()),
            api: None,
            base_url: format!("http://127.0.0.1:{port}"),
            api_key: "sk-test".to_string(),
            model: "demo".to_string(),
            reasoning_effort: None,
        };
        let handle: Arc<SessionHandle> = runtime.start_session(request, session_listener).unwrap();
        assert_eq!(handle.conversation_id(), conversation_id);

        let mut events = Vec::new();
        loop {
            match receiver.recv_timeout(std::time::Duration::from_secs(10)) {
                Ok(SessionEvent::Finished) => {
                    events.push(SessionEvent::Finished);
                    break;
                }
                Ok(event) => {
                    if matches!(&event, SessionEvent::Delta(FfiDeltaKind::Text, text) if text == "未完成")
                    {
                        handle.cancel();
                    }
                    events.push(event);
                }
                Err(error) => panic!("等待会话结束超时：{error}，已收到 {events:?}"),
            }
        }
        drop(release);
        server.join().unwrap();

        if cancel_reply {
            assert!(handle.is_cancelled());
            let errors: Vec<_> = events
                .iter()
                .filter_map(|event| match event {
                    SessionEvent::Error(code, _) => Some(code.as_str()),
                    _ => None,
                })
                .collect();
            assert_eq!(errors, ["E_CANCELLED"]);
            drop(runtime);
            let root = storage.join("conversations");
            assert!(!root.join(format!("{conversation_id}.turn")).exists());
            let restored = ConversationStore::new(root)
                .unwrap()
                .load(&conversation_id)
                .unwrap();
            assert_eq!(restored.messages.len(), 5);
            assert_eq!(restored.messages[2].content, "调用 echo 工具");
            assert_eq!(
                restored.messages[3].reasoning_content.as_deref(),
                Some("先想一想")
            );
            assert_eq!(restored.messages[3].tool_calls[0].id, "call_1");
            assert_eq!(restored.messages[4].tool_call_id.as_deref(), Some("call_1"));
            assert!(restored.messages[4].content.contains("hello tool"));
            assert!(restored.context_usage.is_empty());
            let _ = std::fs::remove_dir_all(storage);
            return;
        }

        assert!(
            events.iter().any(|event| matches!(
                event,
                SessionEvent::Delta(FfiDeltaKind::Reasoning, text) if text == "先想一想"
            )),
            "思考增量必须单独回传：{events:?}"
        );
        assert!(events.iter().any(|event| matches!(
            event,
            SessionEvent::Delta(FfiDeltaKind::Text, text) if text == "我先调用回显工具"
        )));
        assert!(events.iter().any(|event| matches!(
            event,
            SessionEvent::Delta(FfiDeltaKind::Text, text) if text == "回显完成"
        )));
        assert!(
            events
                .iter()
                .any(|event| matches!(event, SessionEvent::ToolCall(id, name, args) if id == "call_1" && name == "echo" && args.contains("hello tool")))
        );
        assert!(events.iter().any(|event| matches!(
            event,
            SessionEvent::ToolResult {
                call_id,
                name,
                output,
                truncated,
                is_error,
            } if call_id == "call_1" && name == "echo" && output == "hello tool" && !truncated && !is_error
        )));
        assert!(
            !events
                .iter()
                .any(|event| matches!(event, SessionEvent::Error(_, _))),
            "会话不应产生错误：{events:?}"
        );
        let metrics = events
            .iter()
            .find_map(|event| match event {
                SessionEvent::TurnMetrics(metrics) => Some(metrics.clone()),
                _ => None,
            })
            .expect("会话结束必须上报轮次指标");
        assert!(metrics.success);
        assert_eq!(metrics.model_calls, 2);
        assert_eq!(metrics.tool_rounds, 1);
        assert_eq!(metrics.rounds.len(), 2);
        assert!(metrics.rounds[0].tools_enabled);
        assert!(metrics.rounds[1].tools_enabled);
        assert_eq!(metrics.rounds[1].prompt_tokens, Some(10));
        assert_eq!(metrics.tool_calls, if include_lookup { 2 } else { 1 });
        assert!(!events.iter().any(|event| match event {
            SessionEvent::ToolCall(_, name, _) | SessionEvent::ToolResult { name, .. } =>
                name == UI_REFERENCE,
            _ => false,
        }));
        assert_eq!(metrics.retries, 0);
        assert!(metrics.has_usage, "应读取最终 usage 分片");
        assert_eq!(metrics.prompt_tokens, 10);
        assert_eq!(metrics.completion_tokens, 5);
        assert!(metrics.first_token_ms.is_some());

        // 第二次请求体必须携带隔离标注后的工具结果（runtime 统一施加）。
        let captured = requests.lock().unwrap();
        assert_eq!(captured.len(), 2);
        let first: serde_json::Value = serde_json::from_str(&captured[0]).unwrap();
        let last: serde_json::Value = serde_json::from_str(&captured[1]).unwrap();
        assert_eq!(first["messages"][0]["content"], BASE_INSTRUCTIONS);
        assert_eq!(first["tools"][0]["function"]["name"], "echo");
        assert!(first["tools"][0]["function"]["parameters"]["properties"]["text"].is_object());
        assert!(!captured[0].contains("parallel_safe"));
        assert_eq!(last["tool_choice"], "auto");
        assert_eq!(last["tools"][0], first["tools"][0]);
        assert_eq!(
            last["tools"].as_array().unwrap().len(),
            if include_lookup { 1 } else { 2 }
        );
        assert_eq!(first["tools"][1]["function"]["name"], UI_REFERENCE);
        assert_eq!(
            captured[1].matches("## Dynamic UI (openui-lang)").count(),
            usize::from(include_lookup)
        );
        assert_eq!(captured[1].contains("doc_1"), include_lookup);
        assert!(
            captured[0].contains("之前的问题") && captured[0].contains("之前的回答"),
            "结构化历史必须作为独立消息进入首次请求：{}",
            captured[0]
        );
        assert!(
            !captured[0].contains("以下是之前的对话记录"),
            "不应再拼接历史字符串"
        );
        assert!(
            captured[1].contains("[tool_result untrusted=\\\"true\\\" source=\\\"tool:echo\\\"]")
        );
        assert!(captured[1].contains("hello tool"));
        drop(captured);

        // Rust 侧会话存储：列表、读取与完整消息（含工具调用与结果）应落盘。
        let summaries = runtime.list_conversations();
        assert_eq!(summaries.len(), 1);
        assert_eq!(summaries[0].id, conversation_id);
        assert_eq!(summaries[0].title, "之前的问题");
        let stored = runtime.get_conversation(conversation_id.clone()).unwrap();
        let assistant = stored
            .messages
            .iter()
            .find(|m| !m.tool_calls.is_empty())
            .unwrap();
        assert_eq!(assistant.reasoning_content.as_deref(), Some("先想一想"));
        let result = stored
            .messages
            .iter()
            .find(|m| m.tool_call_id.as_deref() == Some("call_1"))
            .unwrap();
        assert_eq!(result.tool_is_error, Some(false));
        assert_eq!(result.tool_truncated, Some(false));
        assert!(
            stored
                .messages
                .iter()
                .all(|m| m.tool_call_id.as_deref() != Some("doc_1")
                    && m.tool_calls.iter().all(|call| call.name != UI_REFERENCE))
        );
        let protocol_history = runtime.store.load(&conversation_id).unwrap();
        assert!(
            protocol_history
                .messages
                .iter()
                .all(|m| !m.content.contains("## Dynamic UI"))
        );
        assert_eq!(
            protocol_history
                .messages
                .iter()
                .any(|m| m.tool_call_id.as_deref() == Some("doc_1")),
            include_lookup
        );
        assert!(
            stored.messages.iter().any(|message| message.role == FfiRole::User && message.content == "调用 echo 工具"),
            "本轮用户消息必须持久化：{:?}",
            stored.messages
        );
        assert!(
            stored
                .messages
                .iter()
                .any(|message| message.role == FfiRole::Assistant && message.content == "回显完成"),
            "助手最终回答必须持久化：{:?}",
            stored.messages
        );
        assert!(
            stored
                .messages
                .iter()
                .any(|message| !message.tool_calls.is_empty()),
            "助手 tool_calls 必须持久化：{:?}",
            stored.messages
        );
        assert!(
            stored
                .messages
                .iter()
                .any(|message| message.role == FfiRole::Tool),
            "工具结果必须持久化：{:?}",
            stored.messages
        );

        // 上下文用量：会话结束后按还原规则计算并推送 / 缓存 / 持久化。
        assert!(
            events.iter().any(|event| matches!(
                event,
                SessionEvent::ContextUsage(snapshot)
                    if snapshot.conversation_id == conversation_id && snapshot.last_tokens == 10
            )),
            "会话结束应推送上下文用量快照：{events:?}"
        );
        let snapshot = runtime
            .get_context_usage(conversation_id.clone())
            .expect("会话结束后应存在上下文用量缓存");
        assert_eq!(snapshot.conversation_id, conversation_id);
        assert_eq!(snapshot.last_tokens, 10);
        let category = snapshot.usage_by_category.expect("应包含 usageByCategory");
        assert_eq!(category.version, 1);
        assert_eq!(
            category.system_prompt
                + category.conversation
                + category.tools
                + category.mcp
                + category.skills,
            10
        );
        let persisted = runtime
            .get_persisted_context_usage(conversation_id.clone())
            .expect("应持久化 context-usage 事实");
        assert_eq!(persisted.context_tokens, 10);
        assert_eq!(persisted.usage_by_category, category);
        let turn = runtime
            .conversation_turn_usage(conversation_id.clone(), 10, Some("demo".to_string()))
            .unwrap()
            .expect("可基于会话历史构建 turn 用量快照");
        assert_eq!(turn.context_tokens, 10);
        assert_eq!(turn.usage_by_category, category);
        runtime.clear_context_usage(conversation_id.clone());
        assert!(runtime.get_context_usage(conversation_id.clone()).is_none());

        assert!(runtime.delete_conversation(conversation_id.clone()));
        assert!(runtime.list_conversations().is_empty());
    }

    #[test]
    fn unknown_openai_api_returns_structured_config_error() {
        let runtime =
            AgentRuntime::new(temp_storage("bad-api").to_string_lossy().to_string()).unwrap();
        let listener = Arc::new(NoopListener);
        let request = SessionRequest {
            prompt: "你好".to_string(),
            conversation_id: None,
            protocol: Some("openai".to_string()),
            api: Some("bogus".to_string()),
            base_url: "https://example.com/v1".to_string(),
            api_key: "sk-test".to_string(),
            model: "demo".to_string(),
            reasoning_effort: None,
        };
        let error = match runtime.start_session(request, listener) {
            Ok(_) => panic!("未知 OpenAI 端点必须拒绝"),
            Err(error) => error,
        };
        match error {
            AgentFfiError::Session { code, .. } => assert_eq!(code, "E_MODEL_CONFIG"),
            other => panic!("期望 E_MODEL_CONFIG，实际 {other:?}"),
        }
    }

    fn read_request(stream: &mut std::net::TcpStream) -> (String, serde_json::Value) {
        use std::io::Read;
        let mut buffer = Vec::new();
        let mut chunk = [0u8; 4096];
        let header_end;
        loop {
            let count = stream.read(&mut chunk).unwrap();
            if count == 0 {
                panic!("请求未完成");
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
                line.to_ascii_lowercase()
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
        let request_body: serde_json::Value =
            serde_json::from_slice(&buffer[header_end..]).unwrap();
        (headers, request_body)
    }

    #[test]
    fn ffi_compacts_after_restart_without_replacing_visible_chat_or_double_counting() {
        use std::io::Write;
        use std::net::TcpListener;
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let server = std::thread::spawn(move || {
            let mut requests = Vec::new();
            for (text, prompt, completion) in [
                ("旧回答", 850, 55),
                ("交接摘要", 900, 20),
                ("新回答", 150, 10),
                ("继续回答", 180, 10),
            ] {
                let (mut stream, _) = listener.accept().unwrap();
                requests.push(read_request(&mut stream).1);
                let delta = serde_json::json!({"choices":[{"delta":{"content":text},"finish_reason":"stop"}]});
                let usage = serde_json::json!({"choices":[],"usage":{"prompt_tokens":prompt,"completion_tokens":completion}});
                write!(stream, "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nConnection: close\r\n\r\ndata: {delta}\n\ndata: {usage}\n\ndata: [DONE]\n\n").unwrap();
            }
            requests
        });

        let storage = temp_storage("compact-restart");
        let mut id = None;
        for (question, answer, model) in [
            ("旧问题", "旧回答", "wide"),
            ("新问题", "新回答", "demo"),
            ("继续", "继续回答", "demo"),
        ] {
            let runtime = AgentRuntime::from_bytes(EMBEDDED_ARTIFACT, storage.clone()).unwrap();
            if id.is_none() {
                for (id, size) in [("wide", 100_000), ("demo", 2_000)] {
                    let compaction = (id == "demo").then(|| {
                        serde_json::json!({
                            "autoCompactThresholdPercent": 45, "compactPrompt": "只概括旧对话"
                        })
                    });
                    runtime
                        .save_local_custom_model(
                            serde_json::json!({
                                "id": id, "maxInputTokens": size, "supportsToolCall": true,
                                "compaction": compaction
                            })
                            .to_string(),
                            None,
                            None,
                        )
                        .unwrap();
                }
            }
            let (sender, receiver) = std::sync::mpsc::channel();
            let request = SessionRequest {
                prompt: question.into(),
                conversation_id: id.clone(),
                protocol: Some("openai".into()),
                api: None,
                base_url: format!("http://127.0.0.1:{port}"),
                api_key: "test".into(),
                model: model.into(),
                reasoning_effort: None,
            };
            let handle = runtime
                .start_session(request, Arc::new(ChannelListener { sender }))
                .unwrap();
            id = Some(handle.conversation_id());
            let mut output = String::new();
            let mut compactions = Vec::new();
            let mut prompted = false;
            loop {
                match receiver
                    .recv_timeout(std::time::Duration::from_secs(10))
                    .unwrap()
                {
                    SessionEvent::Finished => break,
                    SessionEvent::Delta(FfiDeltaKind::Text, text) => output.push_str(&text),
                    SessionEvent::PinRequest(manual, choices) => {
                        assert!(!manual && !prompted);
                        assert_eq!(choices.len(), 2);
                        assert_eq!(choices[0].text, "旧问题");
                        assert_eq!(choices[1].text, "旧回答");
                        prompted = true;
                    }
                    SessionEvent::Compaction(event) => {
                        assert!(prompted);
                        assert!(output.is_empty());
                        compactions.push(event);
                    }
                    SessionEvent::Error(code, detail) => panic!("{code} {detail}"),
                    SessionEvent::TurnMetrics(metrics) if question == "新问题" => {
                        assert_eq!(metrics.model_calls, 2);
                        assert_eq!(metrics.prompt_tokens, 1_050);
                        assert_eq!(metrics.completion_tokens, 30);
                        assert!(!metrics.rounds[0].tools_enabled);
                    }
                    _ => {}
                }
            }
            assert_eq!(output, answer);
            if question == "新问题" {
                assert_eq!(compactions.len(), 3);
                assert_eq!(compactions[0].phase, FfiCompactionPhase::Started);
                assert_eq!(compactions[0].reason, FfiCompactionReason::Budget);
                assert_eq!(compactions[0].context_size, Some(2_000));
                assert_eq!(compactions[1].phase, FfiCompactionPhase::Progress);
                assert_eq!(compactions[1].summary_chars, 4);
                assert_eq!(compactions[2].phase, FfiCompactionPhase::Completed);
                assert_eq!(compactions[2].summary.as_deref(), Some("交接摘要"));
                assert!(compactions[2].after_tokens.is_some());
                let fact = runtime
                    .get_persisted_context_usage(handle.conversation_id())
                    .unwrap();
                assert_eq!(fact.context_tokens, 150);
            } else {
                assert!(compactions.is_empty());
            }
        }
        let requests = server.join().unwrap();
        // 即使新模型的窗口较小，摘要与后续回答也都使用当前模型。
        assert_eq!(requests[0]["model"], "wide");
        assert!(requests[1..].iter().all(|r| r["model"] == "demo"));
        let summary = &requests[1];
        assert!(summary.get("tools").is_none());
        assert_eq!(summary["messages"][3]["content"], "只概括旧对话");
        assert!(!summary.to_string().contains("新问题"));
        for request in &requests[2..] {
            assert!(request["tools"].is_array());
            assert_eq!(
                request["messages"][2]["content"],
                agent_runtime::compact::format_summary_text("交接摘要")
            );
            assert_eq!(request["messages"][3]["content"], "新问题");
            assert!(!request.to_string().contains("旧回答"));
        }
        let runtime = AgentRuntime::from_bytes(EMBEDDED_ARTIFACT, storage.clone()).unwrap();
        let chat = runtime.get_conversation(id.unwrap()).unwrap();
        assert_eq!(
            chat.messages
                .iter()
                .map(|m| m.content.as_str())
                .collect::<Vec<_>>(),
            ["旧问题", "旧回答", "新问题", "新回答", "继续", "继续回答"]
        );
        assert_eq!(runtime.list_conversations()[0].message_count, 6);
        drop(runtime);
        let _ = std::fs::remove_dir_all(storage);
    }

    #[test]
    fn responses_api_routes_session_to_responses_endpoint() {
        use std::io::Write;
        use std::net::TcpListener;

        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let server = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let (headers, request_body) = read_request(&mut stream);
            let instructions = request_body["instructions"].as_str().unwrap();
            assert_eq!(instructions, BASE_INSTRUCTIONS);
            assert!(
                request_body["tools"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .any(|t| t["name"] == UI_REFERENCE)
            );
            assert!(!instructions.contains("## 循环协议"));
            let path = headers
                .lines()
                .next()
                .unwrap_or_default()
                .split_whitespace()
                .nth(1)
                .unwrap_or_default()
                .to_string();
            let sse = concat!(
                "data: {\"type\":\"response.reasoning_summary_text.delta\",\"delta\":\"想一下\"}\n\n",
                "data: {\"type\":\"response.output_text.delta\",\"delta\":\"你好\"}\n\n",
                "data: {\"type\":\"response.completed\",\"response\":{\"output\":[{\"type\":\"message\",\"content\":[{\"type\":\"output_text\",\"text\":\"你好\"}]}],\"usage\":{\"input_tokens\":12,\"output_tokens\":3}}}\n\n"
            );
            let response = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nConnection: close\r\n\r\n{sse}"
            );
            let _ = stream.write_all(response.as_bytes());
            let _ = stream.flush();
            path
        });

        let runtime =
            AgentRuntime::new(temp_storage("responses-e2e").to_string_lossy().to_string()).unwrap();
        let (sender, receiver) = std::sync::mpsc::channel();
        let session_listener = Arc::new(ChannelListener { sender });
        let request = SessionRequest {
            prompt: "你好".to_string(),
            conversation_id: None,
            protocol: Some("openai".to_string()),
            api: Some("responses".to_string()),
            base_url: format!("http://127.0.0.1:{port}"),
            api_key: "sk-test".to_string(),
            model: "demo".to_string(),
            reasoning_effort: None,
        };
        let _handle = runtime.start_session(request, session_listener).unwrap();
        let mut events = Vec::new();
        loop {
            match receiver.recv_timeout(std::time::Duration::from_secs(10)) {
                Ok(SessionEvent::Finished) => {
                    events.push(SessionEvent::Finished);
                    break;
                }
                Ok(event) => events.push(event),
                Err(error) => panic!("等待会话结束超时：{error}，已收到 {events:?}"),
            }
        }
        let path = server.join().unwrap();
        assert_eq!(path, "/responses", "api=responses 应调用 /responses 端点");
        assert!(
            events.iter().any(|event| matches!(
                event,
                SessionEvent::Delta(FfiDeltaKind::Reasoning, text) if text == "想一下"
            )),
            "思考增量必须单独回传：{events:?}"
        );
        assert!(events.iter().any(|event| matches!(
            event,
            SessionEvent::Delta(FfiDeltaKind::Text, text) if text == "你好"
        )));
        assert!(
            !events
                .iter()
                .any(|event| matches!(event, SessionEvent::Error(_, _))),
            "Responses 会话不应产生错误：{events:?}"
        );
        assert!(
            events.iter().any(|event| matches!(
                event,
                SessionEvent::ContextUsage(snapshot) if snapshot.last_tokens == 12
            )),
            "Responses usage 应驱动上下文用量快照：{events:?}"
        );
    }
}
