//! 扩展侧上下文用量缓存与合并推送（对应扩展 m891723，及 m105315 解析规则）：
//! - [`UsageCache`]：按 conversationId 保存 inputTokens/outputTokens/lastTokens/contextSize/
//!   usageByCategory 等；
//! - [`parse_usage_from_session_update`]：从 usage_update / usage 载荷解析用量；
//! - [`ingest_usage_update`] / [`project_context_usage`] / [`reset_context_size`]；
//! - [`CoalescingContextUsageOutlet`]：按间隔合并、去重后推送给 UI。

use crate::calc::UsageByCategory;
use crate::validation::parse_context_usage_by_category;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::collections::HashMap;
use std::sync::Arc;

/// UI 侧上下文用量快照（`toContextUsageSnapshot`）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ContextUsageSnapshot {
    pub conversation_id: String,
    pub last_tokens: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub context_size: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub usage_by_category: Option<UsageByCategory>,
}

/// UsageCache 每会话条目（字段与原始对象一致）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UsageEntry {
    pub input_tokens: i64,
    pub output_tokens: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_tokens: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub context_size: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_output_tokens: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cached_input_tokens: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub credit: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub usage_by_category: Option<UsageByCategory>,
    pub updated_at: u64,
}

/// 一次用量更新（`UsageCache.update` 的入参，`parseUsageFromSessionUpdate` 的返回）。
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UsageUpdate {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub input_tokens: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub output_tokens: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_tokens: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub context_size: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_output_tokens: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cached_input_tokens: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub credit: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub usage_by_category: Option<UsageByCategory>,
}

/// 缓存变化监听器（对应 `onDidChange`）。
type ChangeListener = Arc<dyn Fn(&str) + Send + Sync>;

/// 上下文用量缓存。`update/clear/invalidate_context_size` 会触发变化回调。
#[derive(Default)]
pub struct UsageCache {
    cache: HashMap<String, UsageEntry>,
    listeners: Vec<Option<ChangeListener>>,
}

impl UsageCache {
    pub fn new() -> Self {
        Self::default()
    }

    /// 注册变化监听；返回可用于移除的句柄。
    pub fn on_did_change(&mut self, listener: ChangeListener) -> usize {
        self.listeners.push(Some(listener));
        self.listeners.len() - 1
    }

    pub fn remove_listener(&mut self, handle: usize) -> bool {
        let Some(slot) = self.listeners.get_mut(handle) else {
            return false;
        };
        slot.take().is_some()
    }

    fn fire_change(&self, conversation_id: &str) {
        let active: Vec<ChangeListener> = self
            .listeners
            .iter()
            .filter_map(|slot| slot.clone())
            .collect();
        for listener in active {
            listener(conversation_id);
        }
    }

    /// 原始 `UsageCache.update`：
    /// - 新更新未携带 usageByCategory 时沿用旧值：若 lastTokens 增量 >= 0 则把增量加到
    ///   conversation；增量为负则丢弃分类；
    /// - 其它字段为 undefined 时沿用旧值（inputTokens/outputTokens 缺省为 0）。
    pub fn update(
        &mut self,
        conversation_id: &str,
        update: &UsageUpdate,
        now_ms: u64,
    ) -> UsageEntry {
        let existing = self.cache.get(conversation_id).cloned();
        let mut usage = match update.usage_by_category {
            Some(value) => Some(value),
            None => existing.as_ref().and_then(|entry| entry.usage_by_category),
        };
        if update.usage_by_category.is_none() {
            if let Some(current) = usage {
                let delta = match (
                    update.last_tokens,
                    existing.as_ref().and_then(|entry| entry.last_tokens),
                ) {
                    (Some(new_last), Some(old_last)) => new_last - old_last,
                    _ => 0,
                };
                if delta < 0 {
                    usage = None;
                } else {
                    usage = Some(UsageByCategory {
                        conversation: current.conversation + delta,
                        ..current
                    });
                }
            }
        }
        let entry = UsageEntry {
            input_tokens: update
                .input_tokens
                .or_else(|| existing.as_ref().map(|entry| entry.input_tokens))
                .unwrap_or(0),
            output_tokens: update
                .output_tokens
                .or_else(|| existing.as_ref().map(|entry| entry.output_tokens))
                .unwrap_or(0),
            last_tokens: update
                .last_tokens
                .or_else(|| existing.as_ref().and_then(|entry| entry.last_tokens)),
            context_size: update
                .context_size
                .or_else(|| existing.as_ref().and_then(|entry| entry.context_size)),
            last_output_tokens: update
                .last_output_tokens
                .or_else(|| existing.as_ref().and_then(|entry| entry.last_output_tokens)),
            cached_input_tokens: update.cached_input_tokens.or_else(|| {
                existing
                    .as_ref()
                    .and_then(|entry| entry.cached_input_tokens)
            }),
            credit: update
                .credit
                .or_else(|| existing.as_ref().and_then(|entry| entry.credit)),
            usage_by_category: usage,
            updated_at: now_ms,
        };
        self.cache
            .insert(conversation_id.to_string(), entry.clone());
        self.fire_change(conversation_id);
        entry
    }

    pub fn get(&self, conversation_id: &str) -> Option<&UsageEntry> {
        self.cache.get(conversation_id)
    }

    pub fn contains(&self, conversation_id: &str) -> bool {
        self.cache.contains_key(conversation_id)
    }

    pub fn len(&self) -> usize {
        self.cache.len()
    }

    pub fn is_empty(&self) -> bool {
        self.cache.is_empty()
    }

    /// 原始 `clear(eu)`：指定 conversationId 时删除并触发该会话变化；
    /// 未指定时清空全部并为每个被删除会话触发变化。
    pub fn clear(&mut self, conversation_id: Option<&str>) -> bool {
        match conversation_id {
            Some(id) => {
                let removed = self.cache.remove(id).is_some();
                if removed {
                    self.fire_change(id);
                }
                removed
            }
            None => {
                let keys: Vec<String> = self.cache.keys().cloned().collect();
                if keys.is_empty() {
                    return false;
                }
                self.cache.clear();
                for key in keys {
                    self.fire_change(&key);
                }
                true
            }
        }
    }

    /// 原始 `invalidateContextSize`：仅当 contextSize 有值时清除并通知。
    pub fn invalidate_context_size(&mut self, conversation_id: &str, now_ms: u64) -> bool {
        let Some(entry) = self.cache.get(conversation_id).cloned() else {
            return false;
        };
        if entry.context_size.is_none() {
            return false;
        }
        let updated = UsageEntry {
            context_size: None,
            updated_at: now_ms,
            ..entry
        };
        self.cache.insert(conversation_id.to_string(), updated);
        self.fire_change(conversation_id);
        true
    }

    pub fn entries(&self) -> impl Iterator<Item = (&String, &UsageEntry)> {
        self.cache.iter()
    }
}

fn optional_number_i64(value: Option<&Value>) -> Option<i64> {
    let number = value?.as_f64()?;
    if number.is_finite() {
        Some(number as i64)
    } else {
        None
    }
}

fn optional_number_f64(value: Option<&Value>) -> Option<f64> {
    let number = value?.as_f64()?;
    if number.is_finite() {
        Some(number)
    } else {
        None
    }
}

fn record_field(value: Option<&Value>) -> Option<&Map<String, Value>> {
    value?.as_object()
}

fn first_non_null<'a>(object: &'a Map<String, Value>, keys: &[&str]) -> Option<&'a Value> {
    for key in keys {
        match object.get(*key) {
            None | Some(Value::Null) => continue,
            Some(value) => return Some(value),
        }
    }
    None
}

fn number_or_zero_i64(value: Option<&Value>) -> i64 {
    value
        .and_then(Value::as_f64)
        .filter(|number| number.is_finite())
        .map(|number| number as i64)
        .unwrap_or(0)
}

/// 原始 `parseUsageFromSessionUpdate`（扩展 m891723）：
/// 依次识别：
/// 1. `sessionUpdate === "usage_update"` 或带顶层 `used`/`size` 的更新：
///    inputTokens=used??0、outputTokens=0、lastTokens=used、contextSize=size、
///    credit=meta.usage.credit ?? cost.amount、_meta["codebuddy.ai/usageByCategory"] 分类；
/// 2. `usage` 或 `_meta["codebuddy.ai/usage"]` 中的 `{used|lastTokens|last_tokens}` 或
///    `{size|contextSize|context_size}`：按 usage_update 形态解析；
/// 3. 同一来源的 `inputTokens/outputTokens`（或下划线命名）字段，非零时解析为完整用量。
pub fn parse_usage_from_session_update(update: &Value) -> Option<UsageUpdate> {
    let object = update.as_object()?;
    let session_update = object.get("sessionUpdate").and_then(Value::as_str);
    let used = optional_number_i64(object.get("used"));
    let size = optional_number_i64(object.get("size"));
    if session_update == Some("usage_update") || used.is_some() || size.is_some() {
        if used.is_none() && size.is_none() {
            return None;
        }
        let meta = record_field(object.get("_meta"));
        let meta_usage = record_field(meta.and_then(|meta| meta.get("usage")));
        let credit_meta = optional_number_f64(meta_usage.and_then(|usage| usage.get("credit")));
        let cost = record_field(object.get("cost"));
        let credit_cost = optional_number_f64(cost.and_then(|cost| cost.get("amount")));
        let usage_by_category = meta
            .and_then(|meta| meta.get("codebuddy.ai/usageByCategory"))
            .and_then(parse_context_usage_by_category);
        return Some(UsageUpdate {
            input_tokens: Some(used.unwrap_or(0)),
            output_tokens: Some(0),
            last_tokens: used,
            context_size: size,
            last_output_tokens: None,
            cached_input_tokens: None,
            credit: credit_meta.or(credit_cost),
            usage_by_category,
        });
    }
    let usage = record_field(object.get("usage"));
    let meta = record_field(object.get("_meta"));
    let meta_usage = record_field(meta.and_then(|meta| meta.get("codebuddy.ai/usage")));
    let source = usage.or(meta_usage)?;
    let used_or_last = optional_number_i64(first_non_null(
        source,
        &["used", "lastTokens", "last_tokens"],
    ));
    let size_or_context = optional_number_i64(first_non_null(
        source,
        &["size", "contextSize", "context_size"],
    ));
    if used_or_last.is_some() || size_or_context.is_some() {
        return Some(UsageUpdate {
            input_tokens: Some(used_or_last.unwrap_or(0)),
            output_tokens: Some(0),
            last_tokens: used_or_last,
            context_size: size_or_context,
            last_output_tokens: None,
            cached_input_tokens: None,
            credit: optional_number_f64(first_non_null(source, &["cost", "credit"])),
            usage_by_category: None,
        });
    }
    let input_tokens = number_or_zero_i64(first_non_null(source, &["inputTokens", "input_tokens"]));
    let output_tokens =
        number_or_zero_i64(first_non_null(source, &["outputTokens", "output_tokens"]));
    if input_tokens != 0 || output_tokens != 0 {
        let last_tokens = optional_number_i64(first_non_null(
            source,
            &["lastTokens", "last_tokens", "inputTokens"],
        ))
        .or_else(|| optional_number_i64(source.get("inputTokens")));
        return Some(UsageUpdate {
            input_tokens: Some(input_tokens),
            output_tokens: Some(output_tokens),
            last_tokens,
            context_size: size_or_context,
            last_output_tokens: optional_number_i64(first_non_null(
                source,
                &["lastOutputTokens", "last_output_tokens"],
            )),
            cached_input_tokens: optional_number_i64(first_non_null(
                source,
                &[
                    "cachedInputTokens",
                    "cache_read_input_tokens",
                    "cached_tokens",
                ],
            )),
            credit: optional_number_f64(first_non_null(source, &["credit", "cost"])),
            usage_by_category: None,
        });
    }
    None
}

/// 原始 `toContextUsageSnapshot`：
/// `lastTokens ?? (inputTokens > 0 ? inputTokens : undefined)`，要求 > 0 才返回快照。
pub fn to_context_usage_snapshot(
    conversation_id: &str,
    entry: &UsageEntry,
) -> Option<ContextUsageSnapshot> {
    let last_tokens = entry
        .last_tokens
        .or((entry.input_tokens > 0).then_some(entry.input_tokens))?;
    if last_tokens <= 0 {
        return None;
    }
    Some(ContextUsageSnapshot {
        conversation_id: conversation_id.to_string(),
        last_tokens,
        context_size: entry.context_size,
        usage_by_category: entry.usage_by_category,
    })
}

/// 同步/清空快照的出口（对应扩展 `uiMessageRouter.syncContextUsage/clearContextUsage`）。
pub trait ContextUsageSink: Send + Sync {
    fn sync_context_usage(&self, snapshot: &ContextUsageSnapshot);
    fn clear_context_usage(&self, conversation_id: &str);
}

/// 原始 `projectContextUsage`：有缓存快照时推送给出口。
pub fn project_context_usage(
    cache: &UsageCache,
    conversation_id: &str,
    sink: &dyn ContextUsageSink,
) {
    let Some(entry) = cache.get(conversation_id) else {
        return;
    };
    if let Some(snapshot) = to_context_usage_snapshot(conversation_id, entry) {
        sink.sync_context_usage(&snapshot);
    }
}

/// 原始 `resetContextSize`：先清除 contextSize，再按剩余缓存投影（无快照则清除 UI）。
pub fn reset_context_size(
    cache: &mut UsageCache,
    conversation_id: &str,
    sink: &dyn ContextUsageSink,
    now_ms: u64,
) {
    cache.invalidate_context_size(conversation_id, now_ms);
    match cache
        .get(conversation_id)
        .and_then(|entry| to_context_usage_snapshot(conversation_id, entry))
    {
        Some(snapshot) => sink.sync_context_usage(&snapshot),
        None => sink.clear_context_usage(conversation_id),
    }
}

/// 原始 `ingestUsageUpdate`（扩展 m891723）：
/// - 有 modelId 且 `update._meta` 是对象时写入 `_meta["codebuddy.ai/modelId"]`；
/// - 解析更新并写入缓存，随后投影到出口。
pub fn ingest_usage_update(
    cache: &mut UsageCache,
    conversation_id: &str,
    update: &mut Value,
    model_id: Option<&str>,
    sink: &dyn ContextUsageSink,
    now_ms: u64,
) -> bool {
    if let Some(model_id) = model_id.filter(|value| !value.is_empty()) {
        if let Some(meta) = update
            .as_object_mut()
            .and_then(|object| object.get_mut("_meta"))
            .and_then(Value::as_object_mut)
        {
            meta.insert(
                "codebuddy.ai/modelId".to_string(),
                Value::String(model_id.to_string()),
            );
        }
    }
    let Some(parsed) = parse_usage_from_session_update(update) else {
        return false;
    };
    cache.update(conversation_id, &parsed, now_ms);
    project_context_usage(cache, conversation_id, sink);
    true
}

fn same_context_usage(left: &ContextUsageSnapshot, right: &ContextUsageSnapshot) -> bool {
    left.last_tokens == right.last_tokens
        && left.context_size == right.context_size
        && left.usage_by_category == right.usage_by_category
}

/// `syncContextUsage` 的结果：立即发送 / 已安排定时刷新 / 无需动作。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CoalesceAction {
    None,
    Sent,
    Scheduled(u64),
}

#[derive(Debug, Clone, Default)]
struct OutletEntry {
    last_sent: Option<ContextUsageSnapshot>,
    last_sent_at: Option<u64>,
    pending: Option<ContextUsageSnapshot>,
    timer_active: bool,
}

/// 原始 `createCoalescingContextUsageOutlet` 的状态机：
/// - 距上次发送不足 `interval_ms` 且已有 pending 或内容变化时，先缓存为 pending；
/// - 没有活跃定时器且已超过间隔时立即发送；
/// - 定时器到点调用 [`on_timer_fired`](Self::on_timer_fired) 刷新 pending；
/// - `dispose` / `clear_context_usage` 不再推送。
pub struct CoalescingContextUsageOutlet {
    interval_ms: u64,
    sink: Arc<dyn ContextUsageSink>,
    entries: HashMap<String, OutletEntry>,
    disposed: bool,
}

impl CoalescingContextUsageOutlet {
    /// 原始默认 `intervalMs` 为 250ms。
    pub fn new(sink: Arc<dyn ContextUsageSink>, interval_ms: u64) -> Self {
        Self {
            interval_ms,
            sink,
            entries: HashMap::new(),
            disposed: false,
        }
    }

    pub fn is_disposed(&self) -> bool {
        self.disposed
    }

    fn send(
        entry: &mut OutletEntry,
        snapshot: &ContextUsageSnapshot,
        now_ms: u64,
        sink: &dyn ContextUsageSink,
    ) {
        entry.last_sent = Some(snapshot.clone());
        entry.last_sent_at = Some(now_ms);
        sink.sync_context_usage(snapshot);
    }

    fn flush_entry(&mut self, conversation_id: &str, now_ms: u64) -> bool {
        let Some(entry) = self.entries.get_mut(conversation_id) else {
            return false;
        };
        entry.timer_active = false;
        let Some(pending) = entry.pending.take() else {
            return false;
        };
        if let Some(last) = &entry.last_sent {
            if same_context_usage(last, &pending) {
                return false;
            }
        }
        Self::send(entry, &pending, now_ms, self.sink.as_ref());
        true
    }

    /// 原始 `syncContextUsage(eu)`。
    pub fn sync_context_usage(
        &mut self,
        snapshot: &ContextUsageSnapshot,
        now_ms: u64,
    ) -> CoalesceAction {
        if self.disposed {
            return CoalesceAction::None;
        }
        let interval = self.interval_ms;
        let conversation_id = snapshot.conversation_id.clone();
        let entry = self.entries.entry(conversation_id).or_default();
        let elapsed = match entry.last_sent_at {
            None => f64::INFINITY,
            Some(last) => now_ms.saturating_sub(last) as f64,
        };
        let interval_f = interval as f64;
        let suppressed = entry.pending.is_none()
            && elapsed < interval_f
            && entry
                .last_sent
                .as_ref()
                .is_some_and(|last| same_context_usage(last, snapshot));
        if suppressed {
            return CoalesceAction::None;
        }
        if !entry.timer_active && elapsed >= interval_f {
            let snapshot = snapshot.clone();
            Self::send(entry, &snapshot, now_ms, self.sink.as_ref());
            return CoalesceAction::Sent;
        }
        entry.pending = Some(snapshot.clone());
        if !entry.timer_active {
            entry.timer_active = true;
            let delay = if elapsed.is_finite() {
                (interval_f - elapsed).max(0.0) as u64
            } else {
                0
            };
            return CoalesceAction::Scheduled(delay);
        }
        CoalesceAction::None
    }

    /// 定时器到点：刷新指定会话的非空 pending。
    pub fn on_timer_fired(&mut self, conversation_id: &str, now_ms: u64) -> bool {
        if self.disposed {
            return false;
        }
        self.flush_entry(conversation_id, now_ms)
    }

    /// 原始 `flush(eu?)`：刷新指定会话或全部会话。
    pub fn flush(&mut self, conversation_id: Option<&str>, now_ms: u64) {
        if self.disposed {
            return;
        }
        match conversation_id {
            Some(id) => {
                self.flush_entry(id, now_ms);
            }
            None => {
                let keys: Vec<String> = self.entries.keys().cloned().collect();
                for key in keys {
                    self.flush_entry(&key, now_ms);
                }
            }
        }
    }

    /// 原始 `clearContextUsage(ed)`：取消定时器、移除条目并通知出口清除。
    pub fn clear_context_usage(&mut self, conversation_id: &str) {
        if self.disposed {
            return;
        }
        if let Some(entry) = self.entries.get_mut(conversation_id) {
            entry.timer_active = false;
        }
        self.entries.remove(conversation_id);
        self.sink.clear_context_usage(conversation_id);
    }

    /// 原始 `forget(eu)`：先 flush 再移除条目（不通知出口清除）。
    pub fn forget(&mut self, conversation_id: &str, now_ms: u64) {
        if self.disposed {
            return;
        }
        if self.entries.contains_key(conversation_id) {
            self.flush_entry(conversation_id, now_ms);
            self.entries.remove(conversation_id);
        }
    }

    /// 原始 `dispose()`：停止后续推送并清空所有条目。
    pub fn dispose(&mut self) {
        self.disposed = true;
        for entry in self.entries.values_mut() {
            entry.timer_active = false;
        }
        self.entries.clear();
    }
}
