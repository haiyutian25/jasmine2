use crate::json::Json;

/// 支持的 JSON Schema 关键字白名单。
const SCHEMA_KEYWORDS: &[&str] = &[
    "type",
    "properties",
    "required",
    "items",
    "enum",
    "description",
    "title",
    "default",
    "additionalProperties",
    "minimum",
    "maximum",
    "exclusiveMinimum",
    "exclusiveMaximum",
    "minLength",
    "maxLength",
    "minItems",
    "maxItems",
    "pattern",
    "format",
    "const",
];

const TYPE_NAMES: &[&str] = &["object", "array", "string", "integer", "boolean", "null"];

/// 校验工具参数 JSON Schema 的合法性：
/// - 数值只允许整数或字符串（本仓库 Json 不表示浮点，解析阶段已拒绝浮点）；
/// - 仅允许白名单关键字，`type` 不允许 `number`（避免浮点参数）。
pub fn validate_schema(schema: &Json) -> Result<(), Vec<String>> {
    let mut errors = Vec::new();
    validate_schema_at(schema, "$", &mut errors);
    if errors.is_empty() {
        Ok(())
    } else {
        Err(errors)
    }
}

fn validate_schema_at(schema: &Json, path: &str, errors: &mut Vec<String>) {
    let Some(entries) = schema.as_object() else {
        errors.push(format!("{path} 必须是 JSON Schema 对象"));
        return;
    };
    for (key, value) in entries {
        if !SCHEMA_KEYWORDS.contains(&key.as_str()) {
            errors.push(format!("{path} 使用了不支持的关键字：{key}"));
            continue;
        }
        match key.as_str() {
            "type" => match value {
                Json::Str(name) => {
                    if name == "number" {
                        errors.push(format!(
                            "{path}.type 不允许 number：数值仅允许 integer 或 string"
                        ));
                    } else if !TYPE_NAMES.contains(&name.as_str()) {
                        errors.push(format!("{path}.type 非法：{name}"));
                    }
                }
                Json::Array(items) => {
                    if items.is_empty() {
                        errors.push(format!("{path}.type 数组不能为空"));
                    }
                    for item in items {
                        match item {
                            Json::Str(name) if TYPE_NAMES.contains(&name.as_str()) => {}
                            Json::Str(name) => {
                                errors.push(format!("{path}.type 非法：{name}"));
                            }
                            _ => errors.push(format!("{path}.type 数组元素必须是字符串")),
                        }
                    }
                }
                _ => errors.push(format!("{path}.type 必须是字符串或字符串数组")),
            },
            "properties" => match value {
                Json::Object(props) => {
                    for (prop_name, prop_schema) in props {
                        if prop_name.is_empty() {
                            errors.push(format!("{path}.properties 存在空属性名"));
                        }
                        validate_schema_at(
                            prop_schema,
                            &format!("{path}.properties.{prop_name}"),
                            errors,
                        );
                    }
                }
                _ => errors.push(format!("{path}.properties 必须是对象")),
            },
            "required" => match value {
                Json::Array(items) => {
                    let mut seen = Vec::new();
                    for item in items {
                        match item {
                            Json::Str(name) if !name.is_empty() => {
                                if seen.contains(name) {
                                    errors.push(format!("{path}.required 存在重复项：{name}"));
                                }
                                seen.push(name.clone());
                            }
                            Json::Str(_) => {
                                errors.push(format!("{path}.required 不能包含空字符串"));
                            }
                            _ => errors.push(format!("{path}.required 元素必须是字符串")),
                        }
                    }
                }
                _ => errors.push(format!("{path}.required 必须是字符串数组")),
            },
            "items" => validate_schema_at(value, &format!("{path}.items"), errors),
            "enum" => match value {
                Json::Array(items) => {
                    if items.is_empty() {
                        errors.push(format!("{path}.enum 不能为空数组"));
                    }
                    for item in items {
                        if contains_float_marker(item) {
                            errors.push(format!("{path}.enum 不允许浮点值"));
                        }
                    }
                }
                _ => errors.push(format!("{path}.enum 必须是数组")),
            },
            "description" | "title" | "pattern" | "format" => {
                if value.as_str().is_none() {
                    errors.push(format!("{path}.{key} 必须是字符串"));
                }
            }
            "default" | "const" => {
                if contains_float_marker(value) {
                    errors.push(format!("{path}.{key} 不允许浮点值"));
                }
            }
            "additionalProperties" => match value {
                Json::Bool(_) => {}
                Json::Object(_) => {
                    validate_schema_at(value, &format!("{path}.additionalProperties"), errors)
                }
                _ => errors.push(format!("{path}.additionalProperties 必须是布尔值或 Schema")),
            },
            "minimum" | "maximum" | "exclusiveMinimum" | "exclusiveMaximum" => {
                if value.as_i64().is_none() {
                    errors.push(format!("{path}.{key} 必须是整数"));
                }
            }
            "minLength" | "maxLength" | "minItems" | "maxItems" => match value.as_i64() {
                Some(number) if number >= 0 => {}
                _ => errors.push(format!("{path}.{key} 必须是非负整数")),
            },
            _ => {}
        }
    }
}

fn contains_float_marker(_value: &Json) -> bool {
    // Json 类型本身不承载浮点；此函数保留为约束占位，浮点在解析阶段已被拒绝。
    false
}

/// 按 Schema 校验调用参数；返回全部不满足项。
pub fn validate_instance(schema: &Json, value: &Json) -> Result<(), Vec<String>> {
    let mut errors = Vec::new();
    validate_instance_at(schema, value, "$", &mut errors);
    if errors.is_empty() {
        Ok(())
    } else {
        Err(errors)
    }
}

fn validate_instance_at(schema: &Json, value: &Json, path: &str, errors: &mut Vec<String>) {
    let Some(entries) = schema.as_object() else {
        errors.push(format!("{path} 的 Schema 非法"));
        return;
    };
    for (key, keyword) in entries {
        match key.as_str() {
            "type" => {
                let allowed: Vec<&str> = match keyword {
                    Json::Str(name) => vec![name.as_str()],
                    Json::Array(items) => items.iter().filter_map(Json::as_str).collect(),
                    _ => Vec::new(),
                };
                if !allowed.is_empty() && !allowed.iter().any(|name| type_matches(name, value)) {
                    errors.push(format!(
                        "{path} 类型不匹配：期望 {}，实际 {}",
                        allowed.join("|"),
                        type_of(value)
                    ));
                }
            }
            "properties" => {
                if let (Json::Object(props), Json::Object(value_entries)) = (keyword, value) {
                    for (prop_name, prop_schema) in props {
                        if let Some((_, prop_value)) = value_entries
                            .iter()
                            .find(|(entry_key, _)| entry_key == prop_name)
                        {
                            validate_instance_at(
                                prop_schema,
                                prop_value,
                                &format!("{path}.{prop_name}"),
                                errors,
                            );
                        }
                    }
                }
            }
            "required" => {
                if let Some(required_names) = keyword.as_array() {
                    let Some(value_entries) = value.as_object() else {
                        continue;
                    };
                    for item in required_names {
                        if let Some(name) = item.as_str() {
                            if !value_entries.iter().any(|(entry_key, _)| entry_key == name) {
                                errors.push(format!("{path} 缺少必填字段：{name}"));
                            }
                        }
                    }
                }
            }
            "additionalProperties" => match keyword {
                Json::Bool(false) => {
                    if let (Some(schema_entries), Some(value_entries)) = (
                        schema.get("properties").and_then(Json::as_object),
                        value.as_object(),
                    ) {
                        for (entry_key, _) in value_entries {
                            if !schema_entries
                                .iter()
                                .any(|(prop_name, _)| prop_name == entry_key)
                            {
                                errors.push(format!("{path} 不允许额外字段：{entry_key}"));
                            }
                        }
                    }
                }
                Json::Bool(true) => {}
                Json::Object(_) => {
                    if let Some(value_entries) = value.as_object() {
                        let known: Vec<&str> = schema
                            .get("properties")
                            .and_then(Json::as_object)
                            .map(|props| props.iter().map(|(name, _)| name.as_str()).collect())
                            .unwrap_or_default();
                        for (entry_key, entry_value) in value_entries {
                            if !known.contains(&entry_key.as_str()) {
                                validate_instance_at(
                                    keyword,
                                    entry_value,
                                    &format!("{path}.{entry_key}"),
                                    errors,
                                );
                            }
                        }
                    }
                }
                _ => {}
            },
            "items" => {
                if let Some(items) = value.as_array() {
                    for (index, item) in items.iter().enumerate() {
                        validate_instance_at(keyword, item, &format!("{path}[{index}]"), errors);
                    }
                }
            }
            "enum" => {
                if let Some(allowed) = keyword.as_array() {
                    if !allowed.iter().any(|allowed_value| allowed_value == value) {
                        errors.push(format!("{path} 取值不在枚举范围内"));
                    }
                }
            }
            "const" => {
                if keyword != value {
                    errors.push(format!("{path} 与固定值不一致"));
                }
            }
            "minimum" | "maximum" | "exclusiveMinimum" | "exclusiveMaximum" => {
                if let (Some(actual), Some(bound)) = (value.as_i64(), keyword.as_i64()) {
                    let satisfied = match key.as_str() {
                        "minimum" => actual >= bound,
                        "maximum" => actual <= bound,
                        "exclusiveMinimum" => actual > bound,
                        _ => actual < bound,
                    };
                    if !satisfied {
                        errors.push(format!("{path} 数值超出约束 {key} = {bound}"));
                    }
                }
            }
            "minLength" | "maxLength" => {
                if let (Some(actual), Some(bound)) = (value.as_str(), keyword.as_i64()) {
                    let length = actual.chars().count() as i64;
                    let satisfied = if key == "minLength" {
                        length >= bound
                    } else {
                        length <= bound
                    };
                    if !satisfied {
                        errors.push(format!("{path} 字符串长度不满足 {key} = {bound}"));
                    }
                }
            }
            "minItems" | "maxItems" => {
                if let (Some(items), Some(bound)) = (value.as_array(), keyword.as_i64()) {
                    let length = items.len() as i64;
                    let satisfied = if key == "minItems" {
                        length >= bound
                    } else {
                        length <= bound
                    };
                    if !satisfied {
                        errors.push(format!("{path} 数组长度不满足 {key} = {bound}"));
                    }
                }
            }
            "pattern" => {
                if let (Some(actual), Some(pattern)) = (value.as_str(), keyword.as_str()) {
                    match simple_pattern_matches(pattern, actual) {
                        Ok(matched) => {
                            if !matched {
                                errors.push(format!("{path} 不匹配 pattern：{pattern}"));
                            }
                        }
                        Err(message) => errors.push(format!("{path} pattern 校验失败：{message}")),
                    }
                }
            }
            _ => {}
        }
    }
}

fn simple_pattern_matches(pattern: &str, value: &str) -> Result<bool, String> {
    // 仅支持常见子集：前缀/后缀锚定与普通子串匹配，避免引入正则依赖。
    if let Some(inner) = pattern
        .strip_prefix('^')
        .and_then(|rest| rest.strip_suffix('$'))
    {
        if inner.contains('*') || inner.contains('[') || inner.contains('(') {
            return Err(format!("不支持的正则特性：{pattern}"));
        }
        return Ok(value == inner);
    }
    if let Some(inner) = pattern.strip_suffix('$') {
        if inner.contains('*') || inner.contains('[') || inner.contains('(') {
            return Err(format!("不支持的正则特性：{pattern}"));
        }
        return Ok(value.ends_with(inner));
    }
    if let Some(inner) = pattern.strip_prefix('^') {
        if inner.contains('*') || inner.contains('[') || inner.contains('(') {
            return Err(format!("不支持的正则特性：{pattern}"));
        }
        return Ok(value.starts_with(inner));
    }
    if pattern.contains('*') || pattern.contains('[') || pattern.contains('(') {
        return Err(format!("不支持的正则特性：{pattern}"));
    }
    Ok(value.contains(pattern))
}

fn type_matches(expected: &str, value: &Json) -> bool {
    match expected {
        "object" => matches!(value, Json::Object(_)),
        "array" => matches!(value, Json::Array(_)),
        "string" => matches!(value, Json::Str(_)),
        "integer" => matches!(value, Json::Int(_)),
        "boolean" => matches!(value, Json::Bool(_)),
        "null" => matches!(value, Json::Null),
        _ => false,
    }
}

fn type_of(value: &Json) -> &'static str {
    match value {
        Json::Null => "null",
        Json::Bool(_) => "boolean",
        Json::Int(_) => "integer",
        Json::Str(_) => "string",
        Json::Array(_) => "array",
        Json::Object(_) => "object",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn schema() -> Json {
        Json::parse(
            r#"{
                "type": "object",
                "properties": {
                    "path": {"type": "string", "minLength": 1},
                    "limit": {"type": "integer", "minimum": 1, "maximum": 10}
                },
                "required": ["path"],
                "additionalProperties": false
            }"#,
        )
        .unwrap()
    }

    #[test]
    fn accepts_valid_instance() {
        let value = Json::parse(r#"{"path": "a.txt", "limit": 3}"#).unwrap();
        assert!(validate_instance(&schema(), &value).is_ok());
    }

    #[test]
    fn rejects_missing_and_extra_fields() {
        let value = Json::parse(r#"{"limit": 3, "extra": 1}"#).unwrap();
        let errors = validate_instance(&schema(), &value).unwrap_err();
        assert!(
            errors
                .iter()
                .any(|error| error.contains("缺少必填字段：path"))
        );
        assert!(
            errors
                .iter()
                .any(|error| error.contains("不允许额外字段：extra"))
        );
    }

    #[test]
    fn rejects_number_type_in_schema() {
        let bad = Json::parse(r#"{"type": "number"}"#).unwrap();
        assert!(validate_schema(&bad).is_err());
    }

    #[test]
    fn rejects_unknown_keyword() {
        let bad = Json::parse(r#"{"type": "object", "oneOf": []}"#).unwrap();
        assert!(validate_schema(&bad).is_err());
    }
}
