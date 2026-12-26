//! 会话级用量快照与上下文预算解析
//! （对应 3558 m11630 的 `resolveSessionContextSize`/`buildSessionUsageUpdate` 与
//! component-session-files m98977 的 `resolvePersistedRequestModelId`/`buildSessionUsageSnapshot`）。

use crate::calc::{
    UsageByCategory, compute_usage_by_category, strip_first_hidden_section,
};
use agent_models::CustomModel;
use agent_protocol::{Message, Role};
use serde_json::Value;

/// 会话级用量快照：used = 最近一次模型调用的输入 token；size = 有效上下文预算。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SessionUsageSnapshot {
    pub used: i64,
    pub size: i64,
}

/// 会话级用量更新：快照 + 可选的 usageByCategory。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SessionUsageUpdate {
    pub used: i64,
    pub size: i64,
    pub usage_by_category: Option<UsageByCategory>,
}

/// 会话上下文中解析出的模型 ID（用于上下文预算解析）。
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct PersistedRequestModel {
    pub model_id: Option<String>,
    pub override_context_window: Option<i64>,
}

/// 原始 `resolvePersistedRequestModelId`：从历史最后向前取 providerData.requestModelId。
pub fn resolve_persisted_request_model_id(history: &[Value]) -> Option<String> {
    for item in history.iter().rev() {
        let provider_data = item.get("providerData");
        let model_id = provider_data
            .and_then(|data| data.get("requestModelId"))
            .and_then(Value::as_str);
        if let Some(model_id) = model_id.filter(|value| !value.is_empty()) {
            return Some(model_id.to_string());
        }
    }
    None
}

/// 原始 `resolveSessionContextSize`：
/// - 有显式模型时解析模型；解析不到则返回 None；
/// - 无显式模型且历史非空时返回 None（避免回放时以默认模型预算闪烁）；
/// - 否则用默认模型（Rust 侧无内置目录时由调用方传入 None）。
/// 预算按 `resolveEffectiveContextBudget` 计算：override → defaultLength → 候选首项 → maxInputTokens。
pub fn resolve_session_context_size(
    has_explicit_model: bool,
    history_non_empty: bool,
    model: Option<&CustomModel>,
    override_context_window: Option<i64>,
) -> Option<i64> {
    if has_explicit_model {
        let model = model?;
        return agent_models::resolve_effective_context_budget(
            override_context_window,
            model.context_window.as_ref(),
            model.max_input_tokens,
        );
    }
    if history_non_empty {
        return None;
    }
    let model = model?;
    agent_models::resolve_effective_context_budget(
        override_context_window,
        model.context_window.as_ref(),
        model.max_input_tokens,
    )
}

/// 取会话系统提示词（原始 `resolveSystemInstructions`：string 或函数返回 string；
/// Rust 侧等价于直接传入字符串/默认空串）。用户指令中的隐藏区首标签由
/// [`compute_usage_by_category`] 在历史 user 消息上单独提取。
pub fn resolve_session_system_prompt(system_prompt: &str) -> &str {
    system_prompt
}

/// 原始 `buildSessionUsageSnapshot`：最新 inputTokens 作为 used，上下文预算作为 size。
pub fn build_session_usage_snapshot(
    latest_input_tokens: Option<i64>,
    context_size: Option<i64>,
) -> Option<SessionUsageSnapshot> {
    let used = latest_input_tokens?;
    if used < 0 {
        return None;
    }
    let size = context_size?;
    Some(SessionUsageSnapshot { used, size })
}

/// 原始 `buildSessionUsageUpdate`：快照 + 可选的 usageByCategory。
pub fn build_session_usage_update(
    snapshot: &SessionUsageSnapshot,
    usage_by_category: Option<UsageByCategory>,
) -> SessionUsageUpdate {
    SessionUsageUpdate {
        used: snapshot.used,
        size: snapshot.size,
        usage_by_category,
    }
}

/// 原始 `computeSessionUsageByCategory`：把会话消息历史映射为条目后计算分类。
/// （harness 侧 systemPrompt/tools 由 agent 视图与 session MCP 工具合并传入）
pub fn compute_session_usage_by_category(
    system_prompt: &str,
    tools: &[Value],
    history: &[Value],
    total_tokens: i64,
) -> UsageByCategory {
    compute_usage_by_category(system_prompt, tools, history, total_tokens)
}

/// 将运行时消息历史转换为条目（过滤 system 消息，避免与系统提示词重复计入）。
pub fn runtime_messages_to_history_items(messages: &[Message]) -> Vec<Value> {
    let filtered: Vec<Message> = messages
        .iter()
        .filter(|message| message.role != Role::System)
        .cloned()
        .collect();
    crate::calc::history_items_from_messages(&filtered)
}

/// 辅助：把 `Message` 的 user 内容去隐藏区（预留给需要原文本的调用方）。
pub fn strip_hidden_section(text: &str) -> String {
    strip_first_hidden_section(text)
}
