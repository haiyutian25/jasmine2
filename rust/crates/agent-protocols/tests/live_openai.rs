//! 真实端点联调：只有设置了 `JASMINE_LIVE_API_KEY` 才会真正发请求。
//!
//! 覆盖 OpenAI 两套端点的流式路径：增量文本、推理片段、结束标记与截断。
//!
//! ```text
//! JASMINE_LIVE_API_KEY=... JASMINE_LIVE_BASE_URL=https://api.deepseek.com \
//! JASMINE_LIVE_MODEL=deepseek-flash \
//! cargo test -p agent-protocols --test live_openai -- --nocapture --test-threads=1
//! ```

use agent_protocol::Message;
use agent_protocols::openai::{chat, responses};
use agent_transport::HttpClient;
use futures_util::StreamExt;
use std::time::Duration;

fn env(name: &str) -> Option<String> {
    std::env::var(name)
        .ok()
        .map(|value| value.trim().to_owned())
        .filter(|value| !value.is_empty())
}

fn base_url() -> String {
    env("JASMINE_LIVE_BASE_URL").unwrap_or_else(|| "https://api.deepseek.com".to_owned())
}

fn model() -> String {
    env("JASMINE_LIVE_MODEL").unwrap_or_else(|| "deepseek-flash".to_owned())
}

fn url(path: &str) -> String {
    format!("{}/{}", base_url().trim_end_matches('/'), path)
}

fn messages() -> Vec<Message> {
    vec![
        Message::system("回答尽量简短，不要超过二十个字。"),
        Message::user("用一句话介绍你自己。"),
    ]
}

fn api_key() -> Option<String> {
    let key = env("JASMINE_LIVE_API_KEY");
    if key.is_none() {
        eprintln!("跳过：没有设置 JASMINE_LIVE_API_KEY");
    }
    key
}

fn client() -> HttpClient {
    HttpClient::new(Duration::from_secs(120)).expect("构建 HTTP 客户端")
}

fn chat_headers(auth: &str) -> [(&str, &str); 2] {
    [
        ("Authorization", auth),
        ("Content-Type", "application/json"),
    ]
}

#[tokio::test]
async fn chat_completions_streams_reasoning_then_text() {
    let Some(key) = api_key() else {
        return;
    };
    let auth = format!("Bearer {key}");
    let body = chat::build_body(&model(), &messages(), Some(0.2), Some(256), true);
    let mut response = client()
        .post_stream(&url("chat/completions"), &chat_headers(&auth), &body)
        .await
        .expect("chat 流式请求");

    let mut text = String::new();
    let mut reasoning = String::new();
    let mut finish_reason: Option<String> = None;

    while let Some(event) = response.events.next().await {
        let event = event.expect("SSE 事件");
        let Some(chunk) = chat::decode(&event).expect("chunk 解析") else {
            continue;
        };
        if let Some(delta) = chunk.text() {
            text.push_str(delta);
        }
        if let Some(delta) = chunk.reasoning() {
            reasoning.push_str(delta);
        }
        if let Some(reason) = chunk.finish_reason() {
            finish_reason = Some(reason.to_owned());
        }
    }

    eprintln!(
        "[chat 流式] 正文 {} 字 / 思考 {} 字，finish_reason={finish_reason:?}，全文={text}",
        text.chars().count(),
        reasoning.chars().count()
    );
    assert!(!text.trim().is_empty(), "正文为空");
    assert!(
        !reasoning.trim().is_empty(),
        "推理模型应流出 reasoning_content"
    );
    assert_eq!(
        finish_reason.as_deref(),
        Some("stop"),
        "256 预算下应正常结束"
    );
}

#[tokio::test]
async fn chat_completions_stream_reports_truncation() {
    let Some(key) = api_key() else {
        return;
    };
    let auth = format!("Bearer {key}");
    let body = chat::build_body(&model(), &messages(), Some(0.2), Some(64), true);
    let mut response = client()
        .post_stream(&url("chat/completions"), &chat_headers(&auth), &body)
        .await
        .expect("chat 截断流式请求");

    let mut finish_reason: Option<String> = None;
    let mut truncated = false;

    while let Some(event) = response.events.next().await {
        let event = event.expect("SSE 事件");
        let Some(chunk) = chat::decode(&event).expect("chunk 解析") else {
            continue;
        };
        if let Some(reason) = chunk.finish_reason() {
            finish_reason = Some(reason.to_owned());
            truncated = chunk.is_truncated();
        }
    }

    eprintln!("[chat 截断流式] finish_reason={finish_reason:?} 截断={truncated}");
    assert_eq!(
        finish_reason.as_deref(),
        Some("length"),
        "64 token 预算下应当被截断"
    );
    assert!(truncated);
}

#[tokio::test]
async fn responses_streams_incrementally() {
    let Some(key) = api_key() else {
        return;
    };
    let auth = format!("Bearer {key}");
    let body = responses::build_body(&model(), &messages(), None, Some(1024), true);
    let mut response = client()
        .post_stream(&url("responses"), &chat_headers(&auth), &body)
        .await
        .expect("responses 流式请求");

    let mut text = String::new();
    let mut deltas = 0usize;
    let mut completed = false;

    while let Some(event) = response.events.next().await {
        let event = event.expect("SSE 事件");
        let Some(decoded) = responses::decode(&event).expect("responses 事件解析") else {
            continue;
        };
        if let Some(delta) = decoded.text() {
            deltas += 1;
            text.push_str(delta);
        }
        if decoded.is_completed() {
            completed = true;
        }
    }

    eprintln!("[responses 流式] 正文 {deltas} 段，completed={completed}，全文={text}");
    assert!(completed, "流结束时没有看到 response.completed");
    assert!(deltas > 1, "只收到 {deltas} 段正文增量");
}

#[tokio::test]
async fn responses_stream_reports_how_a_truncated_run_ends() {
    let Some(key) = api_key() else {
        return;
    };
    let auth = format!("Bearer {key}");
    let body = responses::build_body(&model(), &messages(), None, Some(64), true);
    let mut response = client()
        .post_stream(&url("responses"), &chat_headers(&auth), &body)
        .await
        .expect("responses 截断流式请求");

    let mut completed = false;
    let mut incomplete = false;

    while let Some(event) = response.events.next().await {
        let event = event.expect("SSE 事件");
        let Some(decoded) = responses::decode(&event).expect("responses 事件解析") else {
            continue;
        };
        if decoded.is_completed() {
            completed = true;
        }
        if decoded.is_incomplete() {
            incomplete = true;
        }
    }

    eprintln!("[responses 截断流式] completed={completed} incomplete={incomplete}");
    assert!(
        completed || incomplete,
        "流没有以 response.completed 或 response.incomplete 收尾"
    );
}
