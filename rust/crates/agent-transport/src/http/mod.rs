//! HTTP 传输：统一的连接、超时与状态码错误映射。

mod client;
mod error;

pub use client::{HttpClient, HttpConfig, StreamResponse, parse_retry_after_ms};
