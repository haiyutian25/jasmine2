use super::*;
use agent_protocol::{ContextKind, ContextMetadata, MediaPart, Message};
use serde_json::json;
use std::net::TcpListener;
use std::time::Duration;

fn request_for(id: &str, port: u16, prompt: &str) -> SessionRequest {
    SessionRequest {
        prompt: prompt.into(),
        conversation_id: Some(id.into()),
        protocol: Some("openai".into()),
        api: Some("responses".into()),
        base_url: format!("http://127.0.0.1:{port}/v1"),
        api_key: String::from("test"),
        model: "demo".into(),
        reasoning_effort: None,
    }
}

#[test]
fn manual_summary_uses_one_standard_chat_request() {
    let reply = concat!(
        "data: {\"choices\":[{\"delta\":{\"content\":\"notes\"},\"finish_reason\":\"stop\"}]}\n\n",
        "data: [DONE]\n\n"
    );
    let body = manual_summary_request(None, "/v1/chat/completions", reply);
    let messages = body["messages"].as_array().unwrap();
    assert_eq!(messages.len(), 4);
    assert_eq!(messages[1]["content"], "question");
    assert_eq!(messages[2]["content"], "answer");
    assert_eq!(
        messages[3]["content"],
        agent_runtime::compact::SUMMARIZATION_PROMPT
    );
    assert!(body.get("tools").is_none() && body.get("input").is_none());
}

#[test]
fn manual_summary_uses_one_standard_responses_request() {
    let reply = concat!(
        "data: {\"type\":\"response.output_text.delta\",\"delta\":\"notes\"}\n\n",
        "data: {\"type\":\"response.completed\",\"response\":{\"output\":[]}}\n\n"
    );
    let body = manual_summary_request(Some("responses"), "/v1/responses", reply);
    assert!(body["instructions"].as_str().is_some_and(|s| !s.is_empty()));
    assert_eq!(
        body,
        json!({
            "model":"demo",
            "stream":true,
            "instructions":body["instructions"],
            "input":[
                {"role":"user","content":"question"},
                {"role":"assistant","content":"answer"},
                {"role":"user","content":agent_runtime::compact::SUMMARIZATION_PROMPT}
            ]
        })
    );
}

fn manual_summary_request(api: Option<&str>, path: &str, reply: &'static str) -> serde_json::Value {
    use std::io::Write;
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let server = std::thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        stream
            .set_read_timeout(Some(Duration::from_secs(5)))
            .unwrap();
        let request = read_request(&mut stream);
        write!(
            stream,
            "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nConnection: close\r\n\r\n{reply}"
        )
        .unwrap();
        request
    });
    let storage = temp_storage("manual-chat");
    let runtime = AgentRuntime::from_bytes(EMBEDDED_ARTIFACT, storage.clone()).unwrap();
    let id = runtime.new_conversation_id();
    let transcript = vec![Message::user("question"), Message::assistant("answer")];
    runtime
        .store
        .save_messages(&id, transcript.clone())
        .unwrap();
    let saved = runtime
        .save_local_custom_model(
            json!({"id":"demo","maxInputTokens":100_000,
            "compaction":{"obsoleteOption":true,"tokenBudget":false}})
            .to_string(),
            None,
            None,
        )
        .unwrap();
    let models: serde_json::Value = serde_json::from_str(&saved.models_json).unwrap();
    assert_eq!(
        models[0]["compaction"],
        json!({
            "tokenBudget": false,
            "retainClientDeveloperMessages": false,
            "retainClientToolOutputs": true,
            "postTurnCompactThresholdPercent": 0
        })
    );
    let mut request = request_for(&id, port, "/compact");
    request.api = api.map(str::to_owned);
    let (sender, receiver) = std::sync::mpsc::channel();
    let _handle = runtime
        .compact_conversation(request, Arc::new(ChannelListener { sender }))
        .unwrap();
    let mut calls = None;
    let mut summary = None;
    loop {
        match receiver.recv_timeout(Duration::from_secs(10)).unwrap() {
            SessionEvent::Finished => break,
            SessionEvent::Compaction(e) if e.phase == FfiCompactionPhase::Completed => {
                summary = e.summary;
            }
            SessionEvent::TurnMetrics(metrics) => calls = Some(metrics.model_calls),
            SessionEvent::Error(code, _) => panic!("summary failed: {code}"),
            SessionEvent::Delta(..) => panic!("unexpected chat output"),
            _ => {}
        }
    }
    assert_eq!(calls, Some(1));
    assert_eq!(summary.as_deref(), Some("notes"));
    let (headers, body) = server.join().unwrap();
    assert!(headers.starts_with(&format!("POST {path} ")));
    drop(runtime);
    let runtime = AgentRuntime::from_bytes(EMBEDDED_ARTIFACT, storage.clone()).unwrap();
    let stored = runtime.store.load(&id).unwrap();
    assert_eq!(stored.messages, transcript);
    let active = stored.into_active_messages();
    assert_eq!(active.len(), 2);
    assert_eq!(
        active[1].content,
        agent_runtime::compact::format_summary_text("notes")
    );
    drop(runtime);
    let _ = std::fs::remove_dir_all(storage);
    body
}

#[test]
fn manual_budget_reset_survives_runtime_restart_and_keeps_the_visible_chat() {
    for pinned in [false, true] {
        let storage = temp_storage("manual-reset");
        let runtime = AgentRuntime::from_bytes(EMBEDDED_ARTIFACT, storage.clone()).unwrap();
        let id = runtime.new_conversation_id();
        let mut first = Message::user("first");
        if pinned {
            first.context = ContextMetadata::pinned();
        }
        let transcript = vec![first.clone(), Message::assistant("answer")];
        runtime
            .store
            .save_messages(&id, transcript.clone())
            .unwrap();
        runtime
            .save_local_custom_model(
                serde_json::json!({
                    "id": "demo", "maxInputTokens": 1000,
                    "compaction": {"tokenBudget":true}
                })
                .to_string(),
                None,
                None,
            )
            .unwrap();
        let (sender, receiver) = std::sync::mpsc::channel();
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        listener.set_nonblocking(true).unwrap();
        let request = request_for(&id, listener.local_addr().unwrap().port(), "ignored");
        let _handle = runtime
            .compact_conversation(request, Arc::new(ChannelListener { sender }))
            .unwrap();
        let mut phases = Vec::new();
        let mut calls = None;
        loop {
            match receiver.recv_timeout(Duration::from_secs(5)).unwrap() {
                SessionEvent::Finished => break,
                SessionEvent::Compaction(event) => {
                    assert_eq!(event.reason, FfiCompactionReason::Manual);
                    assert!(event.summary.is_none());
                    phases.push(event.phase);
                }
                SessionEvent::TurnMetrics(metrics) => calls = Some(metrics.model_calls),
                SessionEvent::Error(code, _) => panic!("reset failed: {code}"),
                _ => panic!("unexpected provider activity during reset"),
            }
        }
        assert_eq!(calls, Some(0));
        assert_eq!(
            listener.accept().unwrap_err().kind(),
            std::io::ErrorKind::WouldBlock
        );
        assert_eq!(
            phases,
            [FfiCompactionPhase::Started, FfiCompactionPhase::Completed]
        );
        drop(runtime);
        let runtime = AgentRuntime::from_bytes(EMBEDDED_ARTIFACT, storage.clone()).unwrap();
        let stored = runtime.store.load(&id).unwrap();
        assert_eq!(stored.messages, transcript);
        let expected: Vec<_> = pinned.then_some(first).into_iter().collect();
        assert_eq!(stored.into_active_messages(), expected);
        assert!(runtime.get_persisted_context_usage(id.clone()).is_none());
        assert_eq!(runtime.get_conversation(id).unwrap().messages.len(), 2);
        drop(runtime);
        let _ = std::fs::remove_dir_all(storage);
    }
}

#[test]
fn host_input_preserves_order_and_rejects_reserved_context() {
    let mut config = RuntimeConfig::default();
    ContextInput::parse(r#"{
        "pinInput":true,
        "media":[{"type":"image","image_url":"picture","width":32,"height":64},
                 {"type":"text","text":"正文"},
                 {"type":"audio_file","file_id":"clip","duration_ms":123,"transcript":"第一段"}],
        "context":[{"kind":"tool_output","key":"build","content":"result","retainAcrossWindows":false},
                   {"kind":"agent","content":"mail","pending":true}]
    }"#).unwrap().apply(&mut config).unwrap();
    assert!(config.pin_input);
    assert!(matches!(
        &config.input_media[..],
        [
            MediaPart::Image {
                width: Some(32),
                ..
            },
            MediaPart::Text { .. },
            MediaPart::AudioFile {
                duration_ms: Some(123),
                ..
            }
        ]
    ));
    assert!(config.input_context[0].is_standalone_tool_output());
    assert_eq!(
        config.input_context[0].context.retain_across_windows,
        Some(false)
    );
    let agent = &config.input_context[1].context;
    assert!(agent.kind == ContextKind::Agent && agent.pending);
    for invalid in [
        r#"{"context":[{"kind":"ordinary","content":"text"}]}"#,
        r#"{"context":[{"kind":"tool_output","content":"text"}]}"#,
        r#"{"context":[{"kind":"prefix","content":"text","pending":true}]}"#,
        r#"{"context":[{"kind":"developer","content":"text","toolCallId":"forged"}]}"#,
    ] {
        assert!(
            ContextInput::parse(invalid)
                .and_then(|input| input.apply(&mut RuntimeConfig::default()))
                .is_err()
        );
    }
}
