//! 用量分类核心估算（对应还原文件 3558 m84954 / m64827 / m6825 / m16386）。
//!
//! 规则与原始实现对齐，唯一的统计口径调整：历史条目里的工具调用
//! （`function_call` / `function_call_result`）计入“工具及子智能体”（tools），
//! 不再计入“对话消息”（conversation），使工具调用次数能直观反映在 tools 分类。
//! - 字符加权：CJK 1.2、ASCII 字母与空白 0.25、其它 0.7；
//! - 历史条目：message（user 消息拆出隐藏区首个 XML 标签作为系统提示词）、
//!   function_call（JSON 字符串）、function_call_result（输出文本）归 tools，图片每张 85；
//! - 工具分桶：`mcp__*` 工具归 mcp；Skill 描述中的 `<available_skills>` 归 skills；
//!   ToolSearch 描述中含 `mcp__` 的整行归 mcp；其余归 tools；
//! - 最大余数法将 5 类估算缩放到 `totalTokens`，保证五类之和精确等于 totalTokens。

use agent_core::json::Json;
use agent_core::manifest::ToolSpec;
use agent_protocol::{Message, Role};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

/// 每张图片按 85 token 计入 conversation（原始 `s = 85`）。
pub const IMAGE_TOKEN_ESTIMATE: f64 = 85.0;

/// `usageByCategory` 结构版本。
pub const CONTEXT_USAGE_BY_CATEGORY_VERSION: u32 = 1;

/// 分类结果在 `_meta` 中的键（原始 `P = "codebuddy.ai/usageByCategory"`）。
pub const CONTEXT_USAGE_BY_CATEGORY_META_KEY: &str = "codebuddy.ai/usageByCategory";

/// 五类分类键（顺序与原始 `CONTEXT_USAGE_CATEGORY_KEYS` 一致）。
pub const CONTEXT_USAGE_CATEGORY_KEYS: [&str; 5] =
    ["systemPrompt", "tools", "skills", "mcp", "conversation"];

/// 五类上下文用量（字段顺序与原始输出对象一致，序列化为 camelCase）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UsageByCategory {
    pub system_prompt: i64,
    pub conversation: i64,
    pub tools: i64,
    pub mcp: i64,
    pub skills: i64,
    pub version: u32,
}

impl Default for UsageByCategory {
    fn default() -> Self {
        Self {
            system_prompt: 0,
            conversation: 0,
            tools: 0,
            mcp: 0,
            skills: 0,
            version: CONTEXT_USAGE_BY_CATEGORY_VERSION,
        }
    }
}

/// 原始 `zeroUsageByCategory`。
pub fn zero_usage_by_category() -> UsageByCategory {
    UsageByCategory::default()
}

/// 估算权重（未缩放前的浮点值）。
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct CategoryEstimates {
    pub system_prompt: f64,
    pub conversation: f64,
    pub tools: f64,
    pub mcp: f64,
    pub skills: f64,
}

/// 历史条目拆分结果（原始 `collectHistoryItemChars` 返回对象，另加 `tools_chars`）。
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct HistoryItemChars {
    pub system_prompt_chars: String,
    pub conversation_chars: String,
    /// 工具调用记录（function_call JSON 与工具结果文本），归入“工具及子智能体”。
    pub tools_chars: String,
    pub image_pieces: i64,
}

/// 工具分桶结果（原始 `collectToolsBuckets` 返回对象）。
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ToolsBuckets {
    pub tools_chars: String,
    pub mcp_chars: String,
    pub skills_chars: String,
}

/// 原始 `weighted`（module 64827）：逐 codePoint 加权。
pub fn weighted(text: &str) -> f64 {
    if text.is_empty() {
        return 0.0;
    }
    let mut cjk = 0u64;
    let mut ascii = 0u64;
    let mut other = 0u64;
    for ch in text.chars() {
        let cp = ch as u32;
        if is_cjk(cp) {
            cjk += 1;
        } else if is_ascii_letter_or_whitespace(cp) {
            ascii += 1;
        } else {
            other += 1;
        }
    }
    1.2 * cjk as f64 + 0.25 * ascii as f64 + 0.7 * other as f64
}

fn is_cjk(code_point: u32) -> bool {
    matches!(
        code_point,
        19968..=40959
            | 13312..=19903
            | 131072..=191471
            | 63744..=64255
            | 12352..=12447
            | 12448..=12543
            | 44032..=55215
    )
}

fn is_ascii_letter_or_whitespace(code_point: u32) -> bool {
    matches!(code_point, 65..=90 | 97..=122 | 32 | 9 | 10 | 13)
}

fn is_word_byte(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || byte == b'_'
}

fn is_js_whitespace(ch: char) -> bool {
    matches!(
        ch,
        '\u{0009}'..='\u{000D}'
            | '\u{0020}'
            | '\u{00A0}'
            | '\u{1680}'
            | '\u{2000}'..='\u{200A}'
            | '\u{2028}'
            | '\u{2029}'
            | '\u{202F}'
            | '\u{205F}'
            | '\u{3000}'
            | '\u{FEFF}'
    )
}

fn find_ascii_case_insensitive(haystack: &str, needle: &str, from: usize) -> Option<usize> {
    if needle.is_empty() {
        return Some(from.min(haystack.len()));
    }
    let bytes = haystack.as_bytes();
    if from >= bytes.len() || bytes.len() - from < needle.len() {
        return None;
    }
    let needle_bytes = needle.as_bytes();
    for index in from..=bytes.len() - needle_bytes.len() {
        if bytes[index..index + needle_bytes.len()].eq_ignore_ascii_case(needle_bytes) {
            return Some(index);
        }
    }
    None
}

/// 提取 `<system-reminder data-role="user-context">...</system-reminder>` 的首个匹配。
/// 返回 (block_start, block_end, inner_text)。
fn find_hidden_block(text: &str) -> Option<(usize, usize, String)> {
    let open_tag = "<system-reminder";
    let role_attr = "data-role=\"user-context\">";
    let close_tag = "</system-reminder>";
    let mut search = 0usize;
    while let Some(open) = find_ascii_case_insensitive(text, open_tag, search) {
        let after_open = open + open_tag.len();
        let rest = &text[after_open..];
        let mut consumed = 0usize;
        let mut has_whitespace = false;
        for ch in rest.chars() {
            if is_js_whitespace(ch) {
                has_whitespace = true;
                consumed += ch.len_utf8();
            } else {
                break;
            }
        }
        if !has_whitespace {
            search = open + 1;
            continue;
        }
        let attr_pos = after_open + consumed;
        let bytes = text.as_bytes();
        let role_bytes = role_attr.as_bytes();
        if attr_pos + role_bytes.len() > bytes.len()
            || !bytes[attr_pos..attr_pos + role_bytes.len()].eq_ignore_ascii_case(role_bytes)
        {
            search = open + 1;
            continue;
        }
        let content_start = attr_pos + role_bytes.len();
        if let Some(close) = find_ascii_case_insensitive(text, close_tag, content_start) {
            let block_end = close + close_tag.len();
            return Some((open, block_end, text[content_start..close].to_string()));
        }
        search = open + 1;
    }
    None
}

/// 在文本中查找首个 `<tag ...>...</tag>`（原始正则 c）并返回匹配起止字节位置。
fn find_first_tag_block(text: &str) -> Option<(usize, usize)> {
    let bytes = text.as_bytes();
    let mut search = 0usize;
    while let Some(rel) = text[search..].find('<') {
        let open = search + rel;
        let first = *bytes.get(open + 1)?;
        if !(first.is_ascii_alphabetic() || first == b'_') {
            search = open + 1;
            continue;
        }
        let name_start = open + 1;
        let mut cursor = name_start + 1;
        while cursor < bytes.len()
            && (bytes[cursor].is_ascii_alphanumeric()
                || bytes[cursor] == b'_'
                || bytes[cursor] == b'-')
        {
            cursor += 1;
        }
        let name_bytes = &bytes[name_start..cursor];
        // 处理 `([a-zA-Z_][\w-]*)\b`：分组最后必须落在 word 字符上，其后为非 word 边界。
        let mut end_len = name_bytes.len();
        while end_len > 0 && !is_word_byte(name_bytes[end_len - 1]) {
            end_len -= 1;
        }
        if end_len == 0 {
            search = open + 1;
            continue;
        }
        let next_is_word = if end_len < name_bytes.len() {
            is_word_byte(name_bytes[end_len])
        } else {
            bytes
                .get(cursor)
                .map(|byte| is_word_byte(*byte))
                .unwrap_or(false)
        };
        if next_is_word {
            search = open + 1;
            continue;
        }
        let tag_name = &text[name_start..name_start + end_len];
        let rest_start = name_start + end_len;
        let Some(gt_rel) = text[rest_start..].find('>') else {
            search = open + 1;
            continue;
        };
        let close_tag = format!("</{tag_name}>");
        let close_search_start = rest_start + gt_rel + 1;
        if let Some(close_rel) = text[close_search_start..].find(&close_tag) {
            let close_start = close_search_start + close_rel;
            return Some((open, close_start + close_tag.len()));
        }
        search = open + 1;
    }
    None
}

/// 原始 `extractFirstHiddenSection`：在隐藏区内容中提取首个 XML 标签片段。
pub fn extract_first_hidden_section(text: &str) -> Option<String> {
    let (_, _, inner) = find_hidden_block(text)?;
    let (start, end) = find_first_tag_block(&inner)?;
    Some(inner[start..end].to_string())
}

/// 原始 `stripFirstHiddenSection`：移除隐藏区内容中首个 XML 标签，保留其余文本。
pub fn strip_first_hidden_section(text: &str) -> String {
    let Some((block_start, block_end, inner)) = find_hidden_block(text) else {
        return text.to_string();
    };
    let Some((match_start, match_end)) = find_first_tag_block(&inner) else {
        return text.to_string();
    };
    let new_inner = format!("{}{}", &inner[..match_start], &inner[match_end..]);
    let block = &text[block_start..block_end];
    let new_block = block.replacen(&inner, &new_inner, 1);
    format!(
        "{}{}{}",
        &text[..block_start],
        new_block,
        &text[block_end..]
    )
}

fn collect_user_message_text(content: Option<&Value>) -> String {
    let Some(content) = content else {
        return String::new();
    };
    if let Value::String(text) = content {
        return text.clone();
    }
    let Some(parts) = content.as_array() else {
        return String::new();
    };
    let mut out = String::new();
    for part in parts {
        let Some(object) = part.as_object() else {
            continue;
        };
        let kind = object.get("type").and_then(Value::as_str);
        if matches!(kind, Some("input_text" | "text" | "output_text")) {
            if let Some(text) = object.get("text").and_then(Value::as_str) {
                out.push_str(text);
            }
        }
        if kind == Some("input_file") {
            if let Some(text) = object.get("text").and_then(Value::as_str) {
                out.push_str(text);
            }
        }
    }
    out
}

fn collect_tool_result_text(output: Option<&Value>) -> String {
    let Some(output) = output else {
        return String::new();
    };
    match output {
        Value::String(text) => text.clone(),
        Value::Null => String::new(),
        Value::Bool(false) => String::new(),
        Value::Number(number) if number.as_f64() == Some(0.0) => String::new(),
        Value::Array(parts) => {
            let mut out = String::new();
            for part in parts {
                let Some(object) = part.as_object() else {
                    continue;
                };
                let kind = object.get("type").and_then(Value::as_str);
                if matches!(kind, Some("input_text" | "text")) {
                    if let Some(text) = object.get("text").and_then(Value::as_str) {
                        out.push_str(text);
                    }
                }
            }
            out
        }
        Value::Object(object) => {
            let kind = object.get("type").and_then(Value::as_str);
            if matches!(kind, Some("input_text" | "text")) {
                if let Some(text) = object.get("text").and_then(Value::as_str) {
                    return text.to_string();
                }
            }
            String::new()
        }
        _ => String::new(),
    }
}

fn count_image_pieces_in_item(item: &Value) -> i64 {
    if item.get("type").and_then(Value::as_str) != Some("message") {
        return 0;
    }
    if item.get("role").and_then(Value::as_str) != Some("user") {
        return 0;
    }
    let Some(parts) = item.get("content").and_then(Value::as_array) else {
        return 0;
    };
    let mut count = 0i64;
    for part in parts {
        let Some(object) = part.as_object() else {
            continue;
        };
        let kind = object.get("type").and_then(Value::as_str);
        if matches!(kind, Some("input_image" | "image" | "image_blob_ref")) {
            count += 1;
        }
    }
    count
}

/// 把 harness 历史条目拆分为系统提示词/对话/工具调用字符与图片数。
pub fn collect_history_item_chars(item: &Value) -> HistoryItemChars {
    let mut result = HistoryItemChars::default();
    let Some(object) = item.as_object() else {
        return result;
    };
    match object.get("type").and_then(Value::as_str) {
        Some("message") => {
            let text = collect_user_message_text(object.get("content"));
            if !text.is_empty() {
                if object.get("role").and_then(Value::as_str) == Some("user") {
                    if let Some(section) = extract_first_hidden_section(&text) {
                        result.system_prompt_chars = section;
                    }
                    result.conversation_chars = strip_first_hidden_section(&text);
                } else {
                    result.conversation_chars = text;
                }
            }
            result.image_pieces = count_image_pieces_in_item(item);
        }
        Some("function_call") => {
            let mut map = Map::new();
            map.insert(
                "type".to_string(),
                Value::String("function_call".to_string()),
            );
            for key in ["name", "callId", "arguments"] {
                if let Some(value) = object.get(key) {
                    map.insert(key.to_string(), value.clone());
                }
            }
            result.tools_chars = serde_json::to_string(&Value::Object(map)).unwrap_or_default();
        }
        Some("function_call_result") => {
            result.tools_chars = collect_tool_result_text(object.get("output"));
        }
        _ => {}
    }
    result
}

/// 匹配描述中的 `<available_skills>...</available_skills>`（大小写不敏感，非贪婪）。
fn match_available_skills(description: &str) -> Vec<String> {
    const OPEN: &str = "<available_skills>";
    const CLOSE: &str = "</available_skills>";
    let mut matches = Vec::new();
    let mut search = 0usize;
    while let Some(open) = find_ascii_case_insensitive(description, OPEN, search) {
        let after_open = open + OPEN.len();
        if let Some(close) = find_ascii_case_insensitive(description, CLOSE, after_open) {
            let end = close + CLOSE.len();
            matches.push(description[open..end].to_string());
            search = end;
        } else {
            search = open + 1;
        }
    }
    matches
}

fn line_has_mcp_tool(line: &str) -> bool {
    let bytes = line.as_bytes();
    let needle = b"mcp__";
    if bytes.len() < needle.len() {
        return false;
    }
    for index in 0..=bytes.len() - needle.len() {
        if &bytes[index..index + needle.len()] == needle {
            let boundary = index == 0 || !is_word_byte(bytes[index - 1]);
            if boundary {
                return true;
            }
        }
    }
    false
}

/// 匹配描述中所有含 `mcp__` 的整行（原始 `/^[^\n]*\bmcp__[^\n]*$/gm`）。
fn match_tool_search_mcp_lines(description: &str) -> Vec<String> {
    let mut lines = Vec::new();
    let mut position = 0usize;
    loop {
        let end = description[position..]
            .find('\n')
            .map(|offset| position + offset)
            .unwrap_or(description.len());
        let line = &description[position..end];
        if line_has_mcp_tool(line) {
            lines.push(line.to_string());
        }
        if end >= description.len() {
            break;
        }
        position = end + 1;
    }
    lines
}

fn remove_first(haystack: &str, needle: &str) -> String {
    if needle.is_empty() {
        return haystack.to_string();
    }
    let Some(index) = haystack.find(needle) else {
        return haystack.to_string();
    };
    format!(
        "{}{}",
        &haystack[..index],
        &haystack[index + needle.len()..]
    )
}

/// 原始 `collectToolsBuckets`：把工具定义 JSON 分到 tools / mcp / skills 三个桶。
pub fn collect_tools_buckets(tools: &[Value]) -> ToolsBuckets {
    let mut tools_chars: Vec<String> = Vec::new();
    let mut mcp_chars: Vec<String> = Vec::new();
    let mut skills_chars: Vec<String> = Vec::new();
    for tool in tools {
        let Some(object) = tool.as_object() else {
            continue;
        };
        let Ok(serialized) = serde_json::to_string(tool) else {
            continue;
        };
        if serialized.is_empty() {
            continue;
        }
        let name = object.get("name").and_then(Value::as_str);
        if name.is_some_and(|name| name.starts_with("mcp__")) {
            mcp_chars.push(serialized);
            continue;
        }
        let description = object.get("description").and_then(Value::as_str);
        let mut remaining = serialized;
        if name == Some("Skill") {
            if let Some(description) = description {
                for matched in match_available_skills(description) {
                    skills_chars.push(matched.clone());
                    remaining = remove_first(&remaining, &matched);
                }
            }
        }
        if name == Some("ToolSearch") {
            if let Some(description) = description {
                for matched in match_tool_search_mcp_lines(description) {
                    mcp_chars.push(matched.clone());
                    remaining = remove_first(&remaining, &matched);
                }
            }
        }
        tools_chars.push(remaining);
    }
    ToolsBuckets {
        tools_chars: tools_chars.join(""),
        mcp_chars: mcp_chars.join(""),
        skills_chars: skills_chars.join(""),
    }
}

/// 原始 `distributeWithConservation`：按最大余数法把 5 类估算缩放到 total_tokens。
pub fn distribute_with_conservation(
    estimates: CategoryEstimates,
    total_tokens: i64,
) -> UsageByCategory {
    let weights = [
        ("systemPrompt", estimates.system_prompt),
        ("conversation", estimates.conversation),
        ("tools", estimates.tools),
        ("mcp", estimates.mcp),
        ("skills", estimates.skills),
    ];
    let weight_sum: f64 = weights.iter().map(|(_, value)| *value).sum();
    if weight_sum <= 0.0 {
        return UsageByCategory {
            system_prompt: 0,
            conversation: total_tokens,
            tools: 0,
            mcp: 0,
            skills: 0,
            version: CONTEXT_USAGE_BY_CATEGORY_VERSION,
        };
    }
    let total = total_tokens as f64;
    let mut floors = [0i64; 5];
    let mut remainders = [0f64; 5];
    let mut floor_sum = 0i64;
    for (index, (_, value)) in weights.iter().enumerate() {
        let share = *value / weight_sum * total;
        let floored = share.floor();
        floors[index] = floored as i64;
        remainders[index] = share - floored;
        floor_sum += floors[index];
    }
    let extra = total_tokens - floor_sum;
    if extra > 0 {
        let mut order: Vec<usize> = (0..5).collect();
        order.sort_by(|left, right| {
            remainders[*right]
                .partial_cmp(&remainders[*left])
                .unwrap_or(std::cmp::Ordering::Equal)
        });
        for &index in order.iter().take(extra.min(5) as usize) {
            floors[index] += 1;
        }
    }
    UsageByCategory {
        system_prompt: floors[0],
        conversation: floors[1],
        tools: floors[2],
        mcp: floors[3],
        skills: floors[4],
        version: CONTEXT_USAGE_BY_CATEGORY_VERSION,
    }
}

/// 原始 `UsageByCategoryCalculator.compute`：
/// 输入系统提示词、工具数组、历史条目与当前上下文 token 数，输出 5 类占比 token。
pub fn compute_usage_by_category(
    system_prompt: &str,
    tools: &[Value],
    history: &[Value],
    total_tokens: i64,
) -> UsageByCategory {
    if total_tokens <= 0 {
        return zero_usage_by_category();
    }
    let mut system_parts: Vec<String> = vec![system_prompt.to_string()];
    let mut conversation_parts: Vec<String> = Vec::new();
    let mut history_tools_parts: Vec<String> = Vec::new();
    let mut image_pieces = 0i64;
    for item in history {
        let chars = collect_history_item_chars(item);
        if !chars.system_prompt_chars.is_empty() {
            system_parts.push(chars.system_prompt_chars);
        }
        if !chars.conversation_chars.is_empty() {
            conversation_parts.push(chars.conversation_chars);
        }
        if !chars.tools_chars.is_empty() {
            history_tools_parts.push(chars.tools_chars);
        }
        image_pieces += chars.image_pieces;
    }
    let buckets = collect_tools_buckets(tools);
    let estimates = CategoryEstimates {
        system_prompt: weighted(&system_parts.join("")),
        conversation: weighted(&conversation_parts.join(""))
            + image_pieces as f64 * IMAGE_TOKEN_ESTIMATE,
        tools: weighted(&buckets.tools_chars) + weighted(&history_tools_parts.join("")),
        mcp: weighted(&buckets.mcp_chars),
        skills: weighted(&buckets.skills_chars),
    };
    distribute_with_conservation(estimates, total_tokens)
}

/// agent_core::Json → serde_json::Value（供工具定义分桶/序列化）。
pub fn core_json_to_value(json: &Json) -> Value {
    match json {
        Json::Null => Value::Null,
        Json::Bool(value) => Value::Bool(*value),
        Json::Int(value) => Value::Number((*value).into()),
        Json::Str(value) => Value::String(value.clone()),
        Json::Array(items) => Value::Array(items.iter().map(core_json_to_value).collect()),
        Json::Object(entries) => {
            let mut map = Map::new();
            for (key, value) in entries {
                map.insert(key.clone(), core_json_to_value(value));
            }
            Value::Object(map)
        }
    }
}

/// 把装配产物的工具定义转换为与 harness 工具对象同构的 JSON（name/description/parameters）。
pub fn tool_specs_to_values(tools: &[ToolSpec]) -> Vec<Value> {
    tools
        .iter()
        .map(|tool| {
            let mut map = Map::new();
            map.insert("name".to_string(), Value::String(tool.name.clone()));
            map.insert(
                "description".to_string(),
                Value::String(tool.description.clone()),
            );
            map.insert(
                "parameters".to_string(),
                core_json_to_value(&tool.parameters),
            );
            Value::Object(map)
        })
        .collect()
}

/// 将一条会话消息转换为 harness 历史条目：
/// - user/assistant/system 消息 → `{type:"message", role, content}`；
/// - assistant.tool_calls → 每个调用一条 `{type:"function_call", name, callId, arguments}`；
/// - tool 角色消息 → `{type:"function_call_result", output}`。
pub fn message_to_history_items(message: &Message) -> Vec<Value> {
    let mut items = Vec::new();
    match message.role {
        Role::System | Role::User | Role::Assistant => {
            let mut object = Map::new();
            object.insert("type".to_string(), Value::String("message".to_string()));
            object.insert(
                "role".to_string(),
                Value::String(message.role.as_str().to_string()),
            );
            object.insert(
                "content".to_string(),
                Value::String(message.content.clone()),
            );
            items.push(Value::Object(object));
            if message.role == Role::Assistant {
                for call in &message.tool_calls {
                    let mut call_object = Map::new();
                    call_object.insert(
                        "type".to_string(),
                        Value::String("function_call".to_string()),
                    );
                    call_object.insert("name".to_string(), Value::String(call.name.clone()));
                    call_object.insert("callId".to_string(), Value::String(call.id.clone()));
                    call_object.insert(
                        "arguments".to_string(),
                        Value::String(call.arguments.clone()),
                    );
                    items.push(Value::Object(call_object));
                }
            }
        }
        Role::Tool => {
            let mut object = Map::new();
            object.insert(
                "type".to_string(),
                Value::String("function_call_result".to_string()),
            );
            object.insert("output".to_string(), Value::String(message.content.clone()));
            items.push(Value::Object(object));
        }
    }
    items
}

/// 批量转换消息历史为历史条目。
pub fn history_items_from_messages(messages: &[Message]) -> Vec<Value> {
    messages.iter().flat_map(message_to_history_items).collect()
}
