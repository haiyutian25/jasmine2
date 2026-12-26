//! 会话级增量用量分类缓存（对应 9835 m39708）。
//!
//! `IncrementalUsageCache` 缓存系统提示词 / 工具 / MCP / 技能的权重，
//! 历史条目只累加新增部分；当历史变短或上次处理位置的前一条引用变化时重置历史累加项。

use crate::calc::{
    CategoryEstimates, IMAGE_TOKEN_ESTIMATE, UsageByCategory, collect_history_item_chars,
    collect_tools_buckets, distribute_with_conservation, weighted, zero_usage_by_category,
};
use serde_json::Value;

/// 增量缓存状态。
#[derive(Debug, Clone, PartialEq)]
pub struct IncrementalUsageCache {
    pub request_id: Option<String>,
    pub agent_name: String,
    pub system_prompt_weight: f64,
    pub tools_weight: f64,
    pub mcp_weight: f64,
    pub skills_weight: f64,
    pub sys_history_weight: f64,
    pub conv_weight: f64,
    /// 新增历史条目中工具调用记录（function_call / function_call_result）的权重。
    pub tool_history_weight: f64,
    pub image_pieces: f64,
    pub processed_history_count: usize,
    pub last_processed_item_ref: Option<Value>,
}

impl IncrementalUsageCache {
    fn reset_history_accumulators(&mut self) {
        self.sys_history_weight = 0.0;
        self.conv_weight = 0.0;
        self.tool_history_weight = 0.0;
        self.image_pieces = 0.0;
        self.processed_history_count = 0;
        self.last_processed_item_ref = None;
    }

    fn estimates(&self) -> CategoryEstimates {
        CategoryEstimates {
            system_prompt: self.system_prompt_weight + self.sys_history_weight,
            conversation: self.conv_weight + self.image_pieces * IMAGE_TOKEN_ESTIMATE,
            tools: self.tools_weight + self.tool_history_weight,
            mcp: self.mcp_weight,
            skills: self.skills_weight,
        }
    }
}

/// 原始 `createIncrementalUsageByCategoryCache`：
/// 用当前会话的系统提示词与工具定义初始化缓存（不处理历史）。
pub fn create_incremental_usage_by_category_cache(
    request_id: impl Into<String>,
    agent_name: Option<&str>,
    system_prompt: &str,
    tools: &[Value],
) -> IncrementalUsageCache {
    let buckets = collect_tools_buckets(tools);
    IncrementalUsageCache {
        request_id: Some(request_id.into()),
        agent_name: agent_name
            .filter(|name| !name.is_empty())
            .unwrap_or("<default>")
            .to_string(),
        system_prompt_weight: weighted(system_prompt),
        tools_weight: weighted(&buckets.tools_chars),
        mcp_weight: weighted(&buckets.mcp_chars),
        skills_weight: weighted(&buckets.skills_chars),
        sys_history_weight: 0.0,
        conv_weight: 0.0,
        tool_history_weight: 0.0,
        image_pieces: 0.0,
        processed_history_count: 0,
        last_processed_item_ref: None,
    }
}

/// 原始 `measureIncrementalUsageByCategory`：
/// 仅遍历上次处理位置之后的新增历史条目，再次按最大余数法缩放到 total_tokens。
///
/// 注意：原始实现用 JS 对象引用比较 `history[processedCount-1] !== lastProcessedItemRef`，
/// Rust 侧没有跨所有权对象身份，这里用条目值相等近似（条目内容变化同样触发重置）。
pub fn measure_incremental_usage_by_category(
    cache: &mut IncrementalUsageCache,
    history: &[Value],
    total_tokens: i64,
) -> UsageByCategory {
    if total_tokens <= 0 {
        return zero_usage_by_category();
    }
    let length = history.len();
    if cache.processed_history_count > 0
        && (cache.processed_history_count > length
            || history.get(cache.processed_history_count - 1)
                != cache.last_processed_item_ref.as_ref())
    {
        cache.reset_history_accumulators();
    }
    let mut index = cache.processed_history_count;
    while index < length {
        let chars = collect_history_item_chars(&history[index]);
        cache.sys_history_weight += weighted(&chars.system_prompt_chars);
        cache.conv_weight += weighted(&chars.conversation_chars);
        cache.tool_history_weight += weighted(&chars.tools_chars);
        cache.image_pieces += chars.image_pieces as f64;
        index += 1;
    }
    cache.processed_history_count = length;
    cache.last_processed_item_ref = if length > 0 {
        history.last().cloned()
    } else {
        None
    };
    distribute_with_conservation(cache.estimates(), total_tokens)
}
