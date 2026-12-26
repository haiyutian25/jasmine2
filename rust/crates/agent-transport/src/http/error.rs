//! 状态码与网络错误的统一映射。
//!
//! Provider 层拿到的错误已经是 [`TransportError`]，不需要各自再判一次状态码。

/// 只保留错误体前面的内容，避免把整页 HTML 塞进日志。
pub(crate) fn truncate_body(body: &str) -> String {
    const LIMIT: usize = 2048;
    if body.len() <= LIMIT {
        return body.to_owned();
    }
    let mut cut = LIMIT;
    while !body.is_char_boundary(cut) {
        cut -= 1;
    }
    format!("{}…", &body[..cut])
}
