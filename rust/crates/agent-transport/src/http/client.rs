//! 统一的 HTTP 客户端：连接复用、超时拆分、TLS 都用 rustls，不依赖系统 OpenSSL。

use crate::http::error::truncate_body;
use crate::sse::{self, EventStream};
use crate::{TransportError, TransportResult};
use reqwest::header::{HeaderMap, HeaderName, HeaderValue, RETRY_AFTER};
use std::time::Duration;

/// 流式请求的返回：状态码 + 已解析成事件流的响应体。
pub struct StreamResponse {
    pub status: u16,
    pub events: EventStream,
}

/// HTTP 客户端的分段超时配置：
/// - `connect_timeout`：TCP/TLS 建连上限；
/// - `request_timeout`：从发起请求到拿到响应头（以及读取错误体）的上限；
/// - `stream_idle_timeout`：流式读取时相邻两个数据块之间的最长空闲等待。
///
/// 不再设置「整次流式请求总时长」上限，长回复不会被固定 60 秒截断。
#[derive(Debug, Clone)]
pub struct HttpConfig {
    pub connect_timeout: Duration,
    pub request_timeout: Duration,
    pub stream_idle_timeout: Duration,
}

impl Default for HttpConfig {
    fn default() -> Self {
        Self {
            connect_timeout: Duration::from_secs(15),
            request_timeout: Duration::from_secs(60),
            // 对齐 codex 默认 stream_idle_timeout = 300s。
            stream_idle_timeout: Duration::from_secs(300),
        }
    }
}

/// 多个 Provider 共用的 HTTP 基础设施。
///
/// 只做「发请求、读响应、把状态码翻译成错误」，鉴权头由调用方按 Provider 规则拼。
#[derive(Debug, Clone)]
pub struct HttpClient {
    inner: reqwest::Client,
    request_timeout: Duration,
    stream_idle_timeout: Duration,
}

impl HttpClient {
    /// 兼容旧调用：`timeout` 同时作为请求超时与流空闲超时。
    pub fn new(timeout: Duration) -> TransportResult<Self> {
        Self::with_config(HttpConfig {
            request_timeout: timeout,
            stream_idle_timeout: timeout,
            ..HttpConfig::default()
        })
    }

    pub fn with_config(config: HttpConfig) -> TransportResult<Self> {
        let inner = reqwest::Client::builder()
            .connect_timeout(config.connect_timeout)
            .pool_idle_timeout(Duration::from_secs(90))
            .pool_max_idle_per_host(8)
            .user_agent(concat!("jasmine-agent/", env!("CARGO_PKG_VERSION")))
            .build()?;
        Ok(Self {
            inner,
            request_timeout: config.request_timeout,
            stream_idle_timeout: config.stream_idle_timeout,
        })
    }

    pub fn request_timeout(&self) -> Duration {
        self.request_timeout
    }

    pub fn stream_idle_timeout(&self) -> Duration {
        self.stream_idle_timeout
    }

    /// 流式 POST：连接建立后把响应体交给 SSE 解析，边到边解。
    ///
    /// 非 2xx 时仅读取有界错误摘要（同样受 `request_timeout` 约束），
    /// 并解析 `Retry-After` 头供上层退避。
    pub async fn post_stream(
        &self,
        url: &str,
        headers: &[(&str, &str)],
        body: &serde_json::Value,
    ) -> TransportResult<StreamResponse> {
        let request = self
            .inner
            .post(url)
            .headers(to_header_map(headers)?)
            .json(body)
            .send();
        let mut response = match tokio::time::timeout(self.request_timeout, request).await {
            Ok(result) => result?,
            Err(_) => {
                return Err(TransportError::Timeout(format!(
                    "等待响应头超过 {}ms",
                    self.request_timeout.as_millis()
                )));
            }
        };
        let status = response.status().as_u16();
        if !(200..300).contains(&status) {
            let retry_after_ms = response
                .headers()
                .get(RETRY_AFTER)
                .and_then(|value| value.to_str().ok())
                .and_then(parse_retry_after_ms);
            // 与 codex 一致：诊断错误体读取失败时不让它掩盖 HTTP 状态与 Retry-After。
            let mut prefix = Vec::new();
            let _ = tokio::time::timeout(self.request_timeout, async {
                while let Ok(Some(chunk)) = response.chunk().await {
                    let remaining = 2049 - prefix.len();
                    prefix.extend_from_slice(&chunk[..chunk.len().min(remaining)]);
                    if prefix.len() >= 2049 {
                        break;
                    }
                }
            })
            .await;
            let text = String::from_utf8_lossy(&prefix);
            return Err(TransportError::Status {
                status,
                body: truncate_body(&text),
                retry_after_ms,
            });
        }
        Ok(StreamResponse {
            status,
            events: sse::decode(response.bytes_stream()),
        })
    }
}

/// 解析 `Retry-After`：支持非负整数秒与 HTTP-date（对齐 codex `RetryAfter`）；
/// 返回相对当前时刻的等待毫秒数，无法解析时返回 `None`。
pub fn parse_retry_after_ms(value: &str) -> Option<u64> {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        return None;
    }
    if trimmed.bytes().all(|byte| byte.is_ascii_digit()) {
        return trimmed
            .parse::<u64>()
            .ok()
            .map(|secs| secs.saturating_mul(1000));
    }
    let target = parse_http_date(trimmed)?;
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|duration| duration.as_secs() as i64)
        .unwrap_or(0);
    let delay = target - now;
    if delay <= 0 {
        Some(0)
    } else {
        Some((delay as u64).saturating_mul(1000))
    }
}

/// 解析 IMF-fixdate（`Sun, 06 Nov 1994 08:49:37 GMT`）为 Unix 秒。
fn parse_http_date(value: &str) -> Option<i64> {
    let parts: Vec<&str> = value.split_whitespace().collect();
    if parts.len() != 6 || !parts[5].eq_ignore_ascii_case("GMT") {
        return None;
    }
    let day: u32 = parts[1].parse().ok()?;
    let month: u32 = match parts[2] {
        "Jan" => 1,
        "Feb" => 2,
        "Mar" => 3,
        "Apr" => 4,
        "May" => 5,
        "Jun" => 6,
        "Jul" => 7,
        "Aug" => 8,
        "Sep" => 9,
        "Oct" => 10,
        "Nov" => 11,
        "Dec" => 12,
        _ => return None,
    };
    let year: i64 = parts[3].parse().ok()?;
    let time: Vec<&str> = parts[4].split(':').collect();
    if time.len() != 3 {
        return None;
    }
    let hour: i64 = time[0].parse().ok()?;
    let minute: i64 = time[1].parse().ok()?;
    let second: i64 = time[2].parse().ok()?;
    if day == 0 || day > 31 || hour > 23 || minute > 59 || second > 60 {
        return None;
    }
    Some(days_from_civil(year, month, day) * 86_400 + hour * 3_600 + minute * 60 + second)
}

fn days_from_civil(year: i64, month: u32, day: u32) -> i64 {
    let year = year - if month <= 2 { 1 } else { 0 };
    let era = if year >= 0 { year } else { year - 399 } / 400;
    let year_of_era = year - era * 400;
    let month = i64::from(month);
    let day_of_year = (153 * (month + if month > 2 { -3 } else { 9 }) + 2) / 5 + i64::from(day) - 1;
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
    era * 146_097 + day_of_era - 719_468
}

fn to_header_map(headers: &[(&str, &str)]) -> TransportResult<HeaderMap> {
    let mut map = HeaderMap::with_capacity(headers.len());
    for (name, value) in headers {
        let name = HeaderName::from_bytes(name.as_bytes())
            .map_err(|error| TransportError::Sse(format!("非法请求头名 {name}：{error}")))?;
        let value = HeaderValue::from_str(value)
            .map_err(|error| TransportError::Sse(format!("非法请求头值 {name}：{error}")))?;
        map.insert(name, value);
    }
    Ok(map)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_retry_after_seconds_and_http_date() {
        assert_eq!(parse_retry_after_ms("2"), Some(2000));
        assert_eq!(parse_retry_after_ms(" 0 "), Some(0));
        assert_eq!(parse_retry_after_ms(""), None);
        // 过去的 HTTP-date 表示立即可重试。
        assert_eq!(
            parse_retry_after_ms("Wed, 21 Oct 2015 07:28:00 GMT"),
            Some(0)
        );
        assert_eq!(parse_retry_after_ms("not a date"), None);
        assert_eq!(
            parse_http_date("Sun, 06 Nov 1994 08:49:37 GMT"),
            Some(784_111_777)
        );
    }
}
