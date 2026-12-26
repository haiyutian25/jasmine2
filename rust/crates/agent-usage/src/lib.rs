//! 上下文用量分类统计（`usageByCategory`）：按还原的原始规则移植。
//!
//! - [`calc`]：字符加权估算、历史条目拆分、工具/MCP/技能分桶、最大余数分配、
//!   [`UsageByCategoryCalculator`](calc::compute_usage_by_category)；
//! - [`credits`]：历史中的请求 credit 聚合（m11630）；
//! - [`incremental`]：会话级增量缓存（9835 m39708）；
//! - [`session`]：会话快照/更新与上下文预算解析（m11630 / session-files）；
//! - [`validation`]：`parseContextUsageByCategory`（m105315）与
//!   `readPersistedContextUsage`（m86013）；
//! - [`cache`]：扩展侧 `UsageCache`、用量更新解析、合并推送出口及接线；
//! - [`turn`]：turn 用量快照 / 事件 / 持久化条目（agent-server m22841）。

pub mod cache;
pub mod calc;
pub mod credits;
pub mod incremental;
pub mod session;
pub mod turn;
pub mod validation;

pub use cache::{
    CoalesceAction, CoalescingContextUsageOutlet, ContextUsageSink, ContextUsageSnapshot,
    UsageCache, UsageEntry, UsageUpdate, ingest_usage_update, parse_usage_from_session_update,
    project_context_usage, reset_context_size, to_context_usage_snapshot,
};
pub use calc::{
    CONTEXT_USAGE_BY_CATEGORY_META_KEY, CONTEXT_USAGE_BY_CATEGORY_VERSION,
    CONTEXT_USAGE_CATEGORY_KEYS, CategoryEstimates, HistoryItemChars, IMAGE_TOKEN_ESTIMATE,
    ToolsBuckets, UsageByCategory, collect_history_item_chars, collect_tools_buckets,
    compute_usage_by_category, distribute_with_conservation, extract_first_hidden_section,
    history_items_from_messages, message_to_history_items, strip_first_hidden_section,
    tool_specs_to_values, weighted, zero_usage_by_category,
};
pub use credits::{collect_request_credits_from_history, round_credit};
pub use incremental::{
    IncrementalUsageCache, create_incremental_usage_by_category_cache,
    measure_incremental_usage_by_category,
};
pub use session::{
    PersistedRequestModel, SessionUsageSnapshot, SessionUsageUpdate, build_session_usage_snapshot,
    build_session_usage_update, compute_session_usage_by_category,
    resolve_persisted_request_model_id, resolve_session_context_size,
    resolve_session_system_prompt, runtime_messages_to_history_items,
};
pub use turn::{
    TurnUsageSnapshot, build_turn_usage_snapshot, turn_usage_snapshot_event,
    turn_usage_snapshot_item,
};
pub use validation::{
    PersistedContextUsage, parse_context_usage_by_category, read_persisted_context_usage,
};
