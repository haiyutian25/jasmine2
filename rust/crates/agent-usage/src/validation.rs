//! 分类结果的解析与持久化校验：
//! - m105315 `parseContextUsageByCategory`：version=1、5 类均为非负有限数、总和 > 0；
//! - m86013 `readPersistedContextUsage`：从历史末尾向前取 `type="context-usage"` 条目，
//!   5 类之和必须严格等于 contextTokens。

use crate::calc::{CONTEXT_USAGE_BY_CATEGORY_VERSION, UsageByCategory};
use serde_json::Value;

/// 原始 `parseContextUsageByCategory`（扩展 m105315）。
pub fn parse_context_usage_by_category(value: &Value) -> Option<UsageByCategory> {
    let object = value.as_object()?;
    if object.get("version").and_then(Value::as_f64)
        != Some(CONTEXT_USAGE_BY_CATEGORY_VERSION as f64)
    {
        return None;
    }
    let token = |key: &str| -> Option<i64> {
        let number = object.get(key)?.as_f64()?;
        if number.is_finite() && number >= 0.0 {
            Some(number as i64)
        } else {
            None
        }
    };
    let system_prompt = token("systemPrompt")?;
    let tools = token("tools")?;
    let skills = token("skills")?;
    let mcp = token("mcp")?;
    let conversation = token("conversation")?;
    if system_prompt + tools + skills + mcp + conversation <= 0 {
        return None;
    }
    Some(UsageByCategory {
        system_prompt,
        conversation,
        tools,
        mcp,
        skills,
        version: CONTEXT_USAGE_BY_CATEGORY_VERSION,
    })
}

/// 持久化的 context-usage 条目解析结果。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PersistedContextUsage {
    pub context_tokens: i64,
    pub usage_by_category: UsageByCategory,
}

/// 原始 `readPersistedContextUsage`（component-session-replay m86013）：
/// 从历史末尾向前找最近一条 `type="context-usage"` 事实并校验；
/// 找到但字段非法时立即返回 None。
pub fn read_persisted_context_usage(history: &[Value]) -> Option<PersistedContextUsage> {
    for item in history.iter().rev() {
        let Some(object) = item.as_object() else {
            continue;
        };
        if object.get("type").and_then(Value::as_str) != Some("context-usage") {
            continue;
        }
        let context_tokens = match object.get("contextTokens").and_then(Value::as_f64) {
            Some(value) if value.is_finite() && value >= 0.0 => value as i64,
            _ => return None,
        };
        let Some(usage) = object.get("usageByCategory") else {
            return None;
        };
        let Some(usage_object) = usage.as_object() else {
            return None;
        };
        if usage_object.get("version").and_then(Value::as_f64)
            != Some(CONTEXT_USAGE_BY_CATEGORY_VERSION as f64)
        {
            return None;
        }
        let read = |key: &str| -> Option<i64> {
            let number = usage_object.get(key)?.as_f64()?;
            if number.is_finite() && number >= 0.0 {
                Some(number as i64)
            } else {
                None
            }
        };
        let system_prompt = read("systemPrompt")?;
        let conversation = read("conversation")?;
        let tools = read("tools")?;
        let mcp = read("mcp")?;
        let skills = read("skills")?;
        if system_prompt + conversation + tools + mcp + skills != context_tokens {
            return None;
        }
        return Some(PersistedContextUsage {
            context_tokens,
            usage_by_category: UsageByCategory {
                system_prompt,
                conversation,
                tools,
                mcp,
                skills,
                version: CONTEXT_USAGE_BY_CATEGORY_VERSION,
            },
        });
    }
    None
}
