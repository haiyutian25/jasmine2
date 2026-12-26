//! turn 级用量快照（对应 agent-server.cjs m22841 的
//! `buildTurnUsageSnapshot` / `turnUsageSnapshotEvent` / `turnUsageSnapshotItem`）。

use crate::calc::{UsageByCategory, compute_usage_by_category};
use serde_json::{Map, Value};
use std::sync::atomic::{AtomicU64, Ordering};

static ITEM_SEQUENCE: AtomicU64 = AtomicU64::new(0);

/// turn 用量快照：contextTokens + usageByCategory + 可选 modelId。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TurnUsageSnapshot {
    pub context_tokens: i64,
    pub model_id: Option<String>,
    pub usage_by_category: UsageByCategory,
}

/// 原始 `buildTurnUsageSnapshot`：
/// - `context_used` 对应 `UsageUtils.getContextUsage(history).used`，非法（<0）返回 None；
/// - 用该 used 作为 totalTokens 调 `computeSessionUsageByCategory`；
/// - modelId 取上下文模型 ID，否则会话 requestOptions/options 的 model。
pub fn build_turn_usage_snapshot(
    system_prompt: &str,
    tools: &[Value],
    history: &[Value],
    context_used: Option<i64>,
    context_model_id: Option<&str>,
    request_model_id: Option<&str>,
) -> Option<TurnUsageSnapshot> {
    let used = context_used?;
    if used < 0 {
        return None;
    }
    let usage_by_category = compute_usage_by_category(system_prompt, tools, history, used);
    let model_id = context_model_id
        .filter(|value| !value.is_empty())
        .or(request_model_id.filter(|value| !value.is_empty()))
        .map(str::to_string);
    Some(TurnUsageSnapshot {
        context_tokens: used,
        model_id,
        usage_by_category,
    })
}

/// 原始 `turnUsageSnapshotEvent`：生成 `agent_event` usage 事件。
pub fn turn_usage_snapshot_event(
    session_id: &str,
    request_id: &str,
    snapshot: &TurnUsageSnapshot,
) -> Value {
    let mut data = Map::new();
    data.insert(
        "contextTokens".to_string(),
        Value::Number(snapshot.context_tokens.into()),
    );
    if let Some(model_id) = &snapshot.model_id {
        data.insert("modelId".to_string(), Value::String(model_id.clone()));
    }
    data.insert(
        "usageByCategory".to_string(),
        serde_json::to_value(snapshot.usage_by_category).unwrap_or(Value::Null),
    );
    let mut origin = Map::new();
    origin.insert("requestId".to_string(), Value::String(request_id.to_string()));
    origin.insert(
        "rootRequestId".to_string(),
        Value::String(request_id.to_string()),
    );
    let mut event = Map::new();
    event.insert("type".to_string(), Value::String("usage".to_string()));
    event.insert("data".to_string(), Value::Object(data));
    let mut object = Map::new();
    object.insert("type".to_string(), Value::String("agent_event".to_string()));
    object.insert(
        "session_id".to_string(),
        Value::String(session_id.to_string()),
    );
    object.insert("origin".to_string(), Value::Object(origin));
    object.insert("event".to_string(), Value::Object(event));
    Value::Object(object)
}

/// 原始 `turnUsageSnapshotItem`：生成持久化历史事实 `type="context-usage"`。
/// 传入自增 sequence/id 时由调用方给出；否则使用内部递增序号生成 id。
pub fn turn_usage_snapshot_item(
    snapshot: &TurnUsageSnapshot,
    parent_id: Option<&str>,
    timestamp_ms: u64,
) -> Value {
    let sequence = ITEM_SEQUENCE.fetch_add(1, Ordering::SeqCst);
    let id = format!("context-usage-{timestamp_ms}-{sequence}");
    turn_usage_snapshot_item_with_id(snapshot, &id, parent_id, timestamp_ms)
}

/// 同上，但显式指定条目 ID（对应原始 `id: eZ.nH()`）。
pub fn turn_usage_snapshot_item_with_id(
    snapshot: &TurnUsageSnapshot,
    id: &str,
    parent_id: Option<&str>,
    timestamp_ms: u64,
) -> Value {
    let mut object = Map::new();
    object.insert(
        "type".to_string(),
        Value::String("context-usage".to_string()),
    );
    object.insert("id".to_string(), Value::String(id.to_string()));
    if let Some(parent_id) = parent_id {
        object.insert("parentId".to_string(), Value::String(parent_id.to_string()));
    }
    object.insert(
        "timestamp".to_string(),
        Value::Number(timestamp_ms.into()),
    );
    object.insert(
        "contextTokens".to_string(),
        Value::Number(snapshot.context_tokens.into()),
    );
    object.insert(
        "usageByCategory".to_string(),
        serde_json::to_value(snapshot.usage_by_category).unwrap_or(Value::Null),
    );
    Value::Object(object)
}
