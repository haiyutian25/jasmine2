use std::fmt;

/// 显式有序 JSON 值：数值仅支持整数，对象为有序键值对列表。
/// 规范化输出时对对象键按字典序升序排序，数组保持原序。
#[derive(Debug, Clone)]
pub enum Json {
    Null,
    Bool(bool),
    Int(i64),
    Str(String),
    Array(Vec<Json>),
    Object(Vec<(String, Json)>),
}

/// 语义相等：对象按规范化后的键序比较，忽略构造/解析时的键顺序差异。
impl PartialEq for Json {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (Json::Null, Json::Null) => true,
            (Json::Bool(left), Json::Bool(right)) => left == right,
            (Json::Int(left), Json::Int(right)) => left == right,
            (Json::Str(left), Json::Str(right)) => left == right,
            (Json::Array(left), Json::Array(right)) => left == right,
            (Json::Object(left), Json::Object(right)) => {
                if left.len() != right.len() {
                    return false;
                }
                let mut left_sorted: Vec<&(String, Json)> = left.iter().collect();
                let mut right_sorted: Vec<&(String, Json)> = right.iter().collect();
                left_sorted.sort_by(|a, b| a.0.cmp(&b.0));
                right_sorted.sort_by(|a, b| a.0.cmp(&b.0));
                left_sorted
                    .iter()
                    .zip(right_sorted.iter())
                    .all(|(a, b)| a.0 == b.0 && a.1 == b.1)
            }
            _ => false,
        }
    }
}

impl Eq for Json {}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JsonError {
    pub message: String,
}

impl fmt::Display for JsonError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for JsonError {}

/// JSON 最大嵌套深度（与 serde_json 默认递归上限一致），防止不可信输入
/// （如模型生成的工具参数）导致递归解析栈溢出。
const MAX_JSON_DEPTH: usize = 128;

impl Json {
    pub fn obj<const N: usize>(entries: [(&str, Json); N]) -> Json {
        Json::Object(
            entries
                .into_iter()
                .map(|(key, value)| (key.to_string(), value))
                .collect(),
        )
    }

    pub fn str(value: impl Into<String>) -> Json {
        Json::Str(value.into())
    }

    pub fn int(value: i64) -> Json {
        Json::Int(value)
    }

    pub fn as_str(&self) -> Option<&str> {
        match self {
            Json::Str(value) => Some(value),
            _ => None,
        }
    }

    pub fn as_bool(&self) -> Option<bool> {
        match self {
            Json::Bool(value) => Some(*value),
            _ => None,
        }
    }

    pub fn as_i64(&self) -> Option<i64> {
        match self {
            Json::Int(value) => Some(*value),
            _ => None,
        }
    }

    pub fn as_array(&self) -> Option<&[Json]> {
        match self {
            Json::Array(items) => Some(items),
            _ => None,
        }
    }

    pub fn as_object(&self) -> Option<&[(String, Json)]> {
        match self {
            Json::Object(entries) => Some(entries),
            _ => None,
        }
    }

    pub fn get(&self, key: &str) -> Option<&Json> {
        self.as_object()?
            .iter()
            .find(|(entry_key, _)| entry_key == key)
            .map(|(_, value)| value)
    }

    /// 设置对象字段：已存在则替换，不存在则追加。
    pub fn set(&mut self, key: &str, value: Json) {
        if let Json::Object(entries) = self {
            if let Some(existing) = entries.iter_mut().find(|(entry_key, _)| entry_key == key) {
                existing.1 = value;
            } else {
                entries.push((key.to_string(), value));
            }
        }
    }

    /// 解析 JSON 文本。数值仅接受整数，出现浮点数返回错误。
    pub fn parse(input: &str) -> Result<Json, JsonError> {
        let mut parser = Parser {
            input,
            bytes: input.as_bytes(),
            pos: 0,
            depth: 0,
        };
        let value = parser.parse_value()?;
        parser.skip_ws();
        if parser.pos != parser.bytes.len() {
            return Err(parser.error("JSON 末尾存在多余内容"));
        }
        Ok(value)
    }

    /// 规范化 JSON：对象键按字典序升序、UTF-8、无多余空白、数组保序。
    pub fn canonical_string(&self) -> String {
        let mut out = String::new();
        self.write_canonical(&mut out);
        out
    }

    fn write_canonical(&self, out: &mut String) {
        match self {
            Json::Null => out.push_str("null"),
            Json::Bool(true) => out.push_str("true"),
            Json::Bool(false) => out.push_str("false"),
            Json::Int(value) => out.push_str(&value.to_string()),
            Json::Str(value) => write_json_string(value, out),
            Json::Array(items) => {
                out.push('[');
                for (index, item) in items.iter().enumerate() {
                    if index > 0 {
                        out.push(',');
                    }
                    item.write_canonical(out);
                }
                out.push(']');
            }
            Json::Object(entries) => {
                let mut sorted: Vec<&(String, Json)> = entries.iter().collect();
                sorted.sort_by(|left, right| left.0.cmp(&right.0));
                out.push('{');
                for (index, (key, value)) in sorted.iter().enumerate() {
                    if index > 0 {
                        out.push(',');
                    }
                    write_json_string(key, out);
                    out.push(':');
                    value.write_canonical(out);
                }
                out.push('}');
            }
        }
    }
}

fn write_json_string(value: &str, out: &mut String) {
    out.push('"');
    for ch in value.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\u{08}' => out.push_str("\\b"),
            '\u{0c}' => out.push_str("\\f"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            ch if (ch as u32) < 0x20 => {
                out.push_str(&format!("\\u{:04x}", ch as u32));
            }
            ch => out.push(ch),
        }
    }
    out.push('"');
}

struct Parser<'a> {
    input: &'a str,
    bytes: &'a [u8],
    pos: usize,
    depth: usize,
}

impl<'a> Parser<'a> {
    fn error(&self, message: &str) -> JsonError {
        JsonError {
            message: format!("JSON 解析失败（位置 {}）：{message}", self.pos),
        }
    }

    fn skip_ws(&mut self) {
        while let Some(byte) = self.bytes.get(self.pos) {
            if matches!(byte, b' ' | b'\t' | b'\n' | b'\r') {
                self.pos += 1;
            } else {
                break;
            }
        }
    }

    fn peek(&self) -> Option<u8> {
        self.bytes.get(self.pos).copied()
    }

    fn parse_value(&mut self) -> Result<Json, JsonError> {
        if self.depth >= MAX_JSON_DEPTH {
            return Err(self.error("嵌套层级超过上限"));
        }
        self.depth += 1;
        let result = self.parse_value_inner();
        self.depth -= 1;
        result
    }

    fn parse_value_inner(&mut self) -> Result<Json, JsonError> {
        self.skip_ws();
        match self.peek() {
            None => Err(self.error("意外结束")),
            Some(b'n') => self.parse_literal("null", Json::Null),
            Some(b't') => self.parse_literal("true", Json::Bool(true)),
            Some(b'f') => self.parse_literal("false", Json::Bool(false)),
            Some(b'"') => Ok(Json::Str(self.parse_string()?)),
            Some(b'[') => self.parse_array(),
            Some(b'{') => self.parse_object(),
            Some(b'-') | Some(b'0'..=b'9') => self.parse_integer(),
            Some(_) => Err(self.error("非法字符")),
        }
    }

    fn parse_literal(&mut self, literal: &str, value: Json) -> Result<Json, JsonError> {
        if self.input[self.pos..].starts_with(literal) {
            self.pos += literal.len();
            Ok(value)
        } else {
            Err(self.error("非法字面量"))
        }
    }

    fn parse_integer(&mut self) -> Result<Json, JsonError> {
        let start = self.pos;
        if self.peek() == Some(b'-') {
            self.pos += 1;
        }
        let digits_start = self.pos;
        while let Some(byte) = self.peek() {
            if byte.is_ascii_digit() {
                self.pos += 1;
            } else {
                break;
            }
        }
        if self.pos == digits_start {
            return Err(self.error("数值缺少数字"));
        }
        if matches!(self.peek(), Some(b'.' | b'e' | b'E')) {
            return Err(self.error("数值仅支持整数（不允许浮点数）"));
        }
        let text = &self.input[start..self.pos];
        let value = text
            .parse::<i64>()
            .map_err(|_| self.error("整数超出范围"))?;
        Ok(Json::Int(value))
    }

    fn parse_string(&mut self) -> Result<String, JsonError> {
        if self.peek() != Some(b'"') {
            return Err(self.error("缺少字符串起始引号"));
        }
        self.pos += 1;
        let mut out = String::new();
        loop {
            let byte = self.peek().ok_or_else(|| self.error("字符串未闭合"))?;
            match byte {
                b'"' => {
                    self.pos += 1;
                    return Ok(out);
                }
                b'\\' => {
                    self.pos += 1;
                    let escape = self.peek().ok_or_else(|| self.error("转义未完成"))?;
                    self.pos += 1;
                    match escape {
                        b'"' => out.push('"'),
                        b'\\' => out.push('\\'),
                        b'/' => out.push('/'),
                        b'b' => out.push('\u{08}'),
                        b'f' => out.push('\u{0c}'),
                        b'n' => out.push('\n'),
                        b'r' => out.push('\r'),
                        b't' => out.push('\t'),
                        b'u' => {
                            let ch = self.parse_unicode_escape()?;
                            out.push(ch);
                        }
                        _ => return Err(self.error("非法转义")),
                    }
                }
                0x00..=0x1f => return Err(self.error("字符串包含未转义控制字符")),
                _ => {
                    let start = self.pos;
                    while let Some(next) = self.bytes.get(self.pos) {
                        if *next == b'"' || *next == b'\\' || *next < 0x20 {
                            break;
                        }
                        self.pos += 1;
                    }
                    out.push_str(&self.input[start..self.pos]);
                }
            }
        }
    }

    fn parse_unicode_escape(&mut self) -> Result<char, JsonError> {
        let first = self.parse_hex4()?;
        if (0xD800..=0xDBFF).contains(&first) {
            if self.peek() == Some(b'\\') && self.bytes.get(self.pos + 1) == Some(&b'u') {
                self.pos += 2;
                let second = self.parse_hex4()?;
                if (0xDC00..=0xDFFF).contains(&second) {
                    let combined = 0x10000 + ((first - 0xD800) << 10) + (second - 0xDC00);
                    return char::from_u32(combined)
                        .ok_or_else(|| self.error("非法 Unicode 代理对"));
                }
            }
            return Err(self.error("非法 Unicode 代理对"));
        }
        char::from_u32(first).ok_or_else(|| self.error("非法 Unicode 码点"))
    }

    fn parse_hex4(&mut self) -> Result<u32, JsonError> {
        let end = self.pos + 4;
        if end > self.bytes.len() {
            return Err(self.error("\\u 转义不完整"));
        }
        let text = &self.input[self.pos..end];
        let value = u32::from_str_radix(text, 16).map_err(|_| self.error("\\u 转义非法"))?;
        self.pos = end;
        Ok(value)
    }

    fn parse_array(&mut self) -> Result<Json, JsonError> {
        self.pos += 1;
        let mut items = Vec::new();
        self.skip_ws();
        if self.peek() == Some(b']') {
            self.pos += 1;
            return Ok(Json::Array(items));
        }
        loop {
            items.push(self.parse_value()?);
            self.skip_ws();
            match self.peek() {
                Some(b',') => {
                    self.pos += 1;
                }
                Some(b']') => {
                    self.pos += 1;
                    return Ok(Json::Array(items));
                }
                _ => return Err(self.error("数组缺少逗号或闭合括号")),
            }
        }
    }

    fn parse_object(&mut self) -> Result<Json, JsonError> {
        self.pos += 1;
        let mut entries: Vec<(String, Json)> = Vec::new();
        self.skip_ws();
        if self.peek() == Some(b'}') {
            self.pos += 1;
            return Ok(Json::Object(entries));
        }
        loop {
            self.skip_ws();
            let key = self.parse_string()?;
            self.skip_ws();
            if self.peek() != Some(b':') {
                return Err(self.error("对象成员缺少冒号"));
            }
            self.pos += 1;
            let value = self.parse_value()?;
            if let Some(existing) = entries.iter_mut().find(|(entry_key, _)| *entry_key == key) {
                existing.1 = value;
            } else {
                entries.push((key, value));
            }
            self.skip_ws();
            match self.peek() {
                Some(b',') => {
                    self.pos += 1;
                }
                Some(b'}') => {
                    self.pos += 1;
                    return Ok(Json::Object(entries));
                }
                _ => return Err(self.error("对象缺少逗号或闭合括号")),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn canonical_sorts_object_keys_and_keeps_array_order() {
        let value = Json::parse(r#"{"b": [3, 1, 2], "a": {"z": true, "y": null}}"#).unwrap();
        assert_eq!(
            value.canonical_string(),
            r#"{"a":{"y":null,"z":true},"b":[3,1,2]}"#
        );
    }

    #[test]
    fn parse_rejects_floats() {
        let error = Json::parse(r#"{"value": 1.5}"#).unwrap_err();
        assert!(error.message.contains("浮点"));
    }

    #[test]
    fn parse_rejects_excessive_nesting_without_stack_overflow() {
        let deep = format!("{}{}", "[".repeat(512), "]".repeat(512));
        let error = Json::parse(&deep).unwrap_err();
        assert!(error.message.contains("嵌套层级"));
        let object_deep = format!("{}1{}", r#"{"a":"#.repeat(200), "}".repeat(200));
        assert!(Json::parse(&object_deep).is_err());
        let shallow = format!("{}{}", "[".repeat(64), "]".repeat(64));
        assert!(Json::parse(&shallow).is_ok());
    }

    #[test]
    fn parse_handles_unicode_escape() {
        let value = Json::parse(r#""\u4f60\u597d\ud83d\ude00""#).unwrap();
        assert_eq!(value.as_str(), Some("你好😀"));
    }

    #[test]
    fn canonical_escapes_control_and_quotes() {
        let value = Json::str("a\"b\\c\n\u{01}");
        assert_eq!(value.canonical_string(), r#""a\"b\\c\n\u0001""#);
    }
}
