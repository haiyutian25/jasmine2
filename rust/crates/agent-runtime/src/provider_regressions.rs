// Protocol regressions exercised through the same stream transport as live sessions.
fn regression_stream(protocol: &str, events: &[&str]) -> ChatResponse {
    let transport = MockTransport::new(vec![MockOutcome::Sse(responses_sse(events))]);
    let p = if protocol == "responses" {
        responses_provider(transport, None)
    } else {
        HttpProvider::for_test_transport(
            Some(protocol),
            "https://mock.local",
            "offline",
            "test-model",
            transport,
            RetryConfig {
                request_max_retries: 0,
                stream_max_retries: 0,
                base_delay_ms: 0,
            },
        )
        .unwrap()
    };
    p.complete(
        &request(),
        &CancelToken::new(),
        &mut RecordingSink::default(),
    )
    .unwrap()
}

#[test]
fn regression_gemini_parts() {
    let r = regression_stream(
        "gemini",
        &[
            r#"{"candidates":[{"content":{"parts":[{"text":"first"},{"text":"thought","thought":true},{"text":"second"}]},"finishReason":"STOP"}]}"#,
        ],
    );
    assert_eq!(r.content, "firstsecond");
}

#[test]
fn regression_gemini_split_tool_ids() {
    let r = regression_stream(
        "gemini",
        &[
            r#"{"candidates":[{"content":{"parts":[{"functionCall":{"name":"echo","args":{"text":"a"}}}]}}]}"#,
            r#"{"candidates":[{"content":{"parts":[{"functionCall":{"name":"echo","args":{"text":"b"}}}]},"finishReason":"STOP"}]}"#,
        ],
    );
    assert_eq!(r.tool_calls.len(), 2);
    assert_ne!(r.tool_calls[0].id, r.tool_calls[1].id);
}

#[test]
fn gemini_generated_ids_reserve_explicit_ids_from_later_events() {
    let r = regression_stream(
        "gemini",
        &[
            r#"{"candidates":[{"content":{"parts":[{"functionCall":{"name":"echo","args":{}}}]}}]}"#,
            r#"{"candidates":[{"content":{"parts":[{"functionCall":{"id":"call_0","name":"echo","args":{}}}]},"finishReason":"STOP"}]}"#,
        ],
    );
    assert_eq!(r.tool_calls[0].id, "call_1");
    assert_eq!(r.tool_calls[1].id, "call_0");
}

#[test]
fn missing_ids_remain_invalid_on_claude_and_responses() {
    let claude = regression_stream(
        "anthropic",
        &[
            r#"{"type":"content_block_start","content_block":{"type":"tool_use","name":"echo"}}"#,
            r#"{"type":"content_block_stop"}"#,
            r#"{"type":"message_stop"}"#,
        ],
    );
    let responses = regression_stream(
        "responses",
        &[
            r#"{"type":"response.completed","response":{"output":[{"type":"function_call","id":"item_only","name":"echo","arguments":"{}"}]}}"#,
        ],
    );
    assert!(claude.tool_calls[0].id.is_empty());
    assert!(responses.tool_calls[0].id.is_empty());
}

#[test]
fn responses_preserves_duplicate_call_ids_for_batch_validation() {
    let r = regression_stream(
        "responses",
        &[
            r#"{"type":"response.output_item.done","output_index":1,"item":{"type":"function_call","call_id":"same","name":"second","arguments":"{}"}}"#,
            r#"{"type":"response.output_item.done","output_index":0,"item":{"type":"function_call","call_id":"same","name":"first","arguments":"{}"}}"#,
            r#"{"type":"response.completed","response":{}}"#,
        ],
    );
    assert_eq!(r.tool_calls.len(), 2);
    assert_eq!(r.tool_calls[0].name, "first");
    assert_eq!(r.tool_calls[1].name, "second");
    assert!(r.tool_calls.iter().all(|call| call.id == "same"));
}

#[test]
fn regression_responses_order_without_terminal_output() {
    let r = regression_stream(
        "responses",
        &[
            r#"{"type":"response.output_item.done","output_index":0,"item":{"type":"function_call","id":"fc_z","call_id":"first","name":"echo","arguments":"{}"}}"#,
            r#"{"type":"response.output_item.done","output_index":1,"item":{"type":"function_call","id":"fc_a","call_id":"second","name":"echo","arguments":"{}"}}"#,
            r#"{"type":"response.completed","response":{"status":"completed"}}"#,
        ],
    );
    assert_eq!(
        r.tool_calls
            .iter()
            .map(|c| c.id.as_str())
            .collect::<Vec<_>>(),
        ["first", "second"]
    );
}

#[test]
fn regression_responses_partial_delta() {
    let r = regression_stream(
        "responses",
        &[
            r#"{"type":"response.output_text.delta","delta":"first"}"#,
            r#"{"type":"response.completed","response":{"status":"completed","output":[{"type":"message","content":[{"type":"output_text","text":"firstsecond"}]}]}}"#,
        ],
    );
    assert_eq!(r.content, "firstsecond");
}

fn regression_status(status: u16, body: &str) -> (usize, usize, ProviderError) {
    let transport = MockTransport::new(
        (0..40)
            .map(|_| {
                MockOutcome::Error(TransportError::Status {
                    status,
                    body: body.into(),
                    retry_after_ms: None,
                })
            })
            .collect(),
    );
    let provider = HttpProvider::for_test_transport(
        Some("openai"),
        "https://mock.local",
        "offline",
        "test-model",
        transport.clone(),
        RetryConfig {
            base_delay_ms: 0,
            ..Default::default()
        },
    )
    .unwrap();
    let mut sink = RecordingSink::default();
    let err = provider
        .complete(&request(), &CancelToken::new(), &mut sink)
        .unwrap_err();
    (transport.requests().len(), sink.retries.len(), err)
}

#[test]
fn regression_quota_exhausted() {
    for body in [
        r#"{"error":{"code":"insufficient_quota","message":"no credits"}}"#,
        r#"{"error":{"type":"insufficient_quota","message":"no credits"}}"#,
    ] {
        let (posts, _, err) = regression_status(429, body);
        assert!(matches!(err, ProviderError::QuotaExceeded(_)));
        assert_eq!(posts, 1);
    }
}

#[test]
fn alternating_request_and_stream_failures_share_one_budget_on_all_routes() {
    for (protocol, api) in [
        ("openai", "chat"),
        ("openai", "responses"),
        ("anthropic", "native"),
        ("gemini", "native"),
    ] {
        let transport = MockTransport::new(
            (0..8)
                .map(|index| {
                    if index % 2 == 0 {
                        MockOutcome::Sse(String::new())
                    } else {
                        MockOutcome::Error(TransportError::Timeout("timeout".into()))
                    }
                })
                .collect(),
        );
        let provider = HttpProvider::for_test_transport(
            Some(protocol),
            "https://mock.local",
            "offline",
            "demo",
            transport.clone(),
            RetryConfig {
                request_max_retries: 2,
                stream_max_retries: 3,
                base_delay_ms: 0,
            },
        )
        .unwrap()
        .with_openai_api(Some(api))
        .unwrap();
        let mut sink = RecordingSink::default();
        let result = provider.complete(&request(), &CancelToken::new(), &mut sink);
        assert!(matches!(result, Err(ProviderError::Transport(_))));
        assert_eq!(transport.requests().len(), 4);
        assert_eq!(sink.retries.len(), 3);
    }
}

#[test]
fn request_failures_do_not_consume_stream_retries() {
    let (posts, retries, _err) = regression_status(503, "busy");

    assert_eq!((posts, retries), (5, 4));
}

#[test]
fn regression_openai_missing_id() {
    let r = regression_stream(
        "openai",
        &[
            r#"{"choices":[{"index":0,"delta":{"tool_calls":[{"index":0,"type":"function","function":{"name":"echo","arguments":"{\"text\":\"a\"}"}}]},"finish_reason":"tool_calls"}]}"#,
        ],
    );
    assert!(
        r.tool_calls[0].id.trim().is_empty(),
        "missing ID replaced before session validation: {:?}",
        r.tool_calls[0].id
    );
}

#[test]
fn regression_reasoning_table_roundtrip() {
    let mut chat = json!({});
    let mut minimal = json!({});
    let mut claude = json!({});
    let mut responses = json!({});
    reasoning::apply_reasoning(
        ProviderProtocol::OpenAi,
        ReasoningProvider::OpenAi,
        &mut chat,
        Some("medium"),
    );
    reasoning::apply_reasoning(
        ProviderProtocol::OpenAi,
        ReasoningProvider::OpenAi,
        &mut minimal,
        Some("minimal"),
    );
    reasoning::apply_reasoning(
        ProviderProtocol::Anthropic,
        ReasoningProvider::Anthropic,
        &mut claude,
        Some("medium"),
    );
    reasoning::apply_reasoning_for_responses(
        ReasoningProvider::OpenAi,
        None,
        &mut responses,
        Some("medium"),
    );

    assert_eq!(chat["reasoning_effort"], "medium");
    assert_eq!(minimal["reasoning_effort"], "minimal");
    assert_eq!(claude["output_config"]["effort"], "medium");
    assert_eq!(responses["reasoning"]["effort"], "medium");
}

#[test]
fn claude_context_includes_cache_hits_and_writes() {
    let r = regression_stream(
        "anthropic",
        &[
            r#"{"type":"message_start","message":{"usage":{"input_tokens":10,"cache_read_input_tokens":500,"cache_creation_input_tokens":20}}}"#,
            r#"{"type":"content_block_delta","delta":{"type":"text_delta","text":"done"}}"#,
            r#"{"type":"message_delta","delta":{"stop_reason":"end_turn"},"usage":{"output_tokens":2}}"#,
            r#"{"type":"message_stop"}"#,
        ],
    );
    let u = r.usage.unwrap();

    assert_eq!(u.prompt_tokens, 530);
    assert_eq!(u.total(), 532);
    assert_eq!(u.cached_prompt_tokens, 500);
    assert_eq!(u.cache_write_prompt_tokens, 20);
}

#[test]
fn regression_non_openai_api_field() {
    let p = HttpProvider::for_test_transport(
        Some("gemini"),
        "https://mock.local",
        "offline",
        "test-model",
        MockTransport::new(vec![]),
        RetryConfig::default(),
    )
    .unwrap();
    assert!(
        p.with_openai_api(Some("native")).is_ok(),
        "RuntimeConfig documents that non-OpenAI protocols ignore api"
    );
}

#[test]
fn regression_schema_pattern_roundtrip() {
    let s = agent_core::Json::parse(r#"{"type":"string","pattern":"^[A-Z]+$"}"#).unwrap();
    assert!(agent_core::validate_schema(&s).is_err());
}

#[derive(Default)]
struct ReviewListener {
    ids: Mutex<Vec<String>>,
}
impl crate::SessionListener for ReviewListener {
    fn on_text_delta(&self, _: &str) {}
    fn on_tool_call(&self, id: &str, _: &str, _: &str) {
        self.ids.lock().unwrap().push(id.to_owned());
    }
    fn on_tool_result(&self, _: &str, _: &str, _: &str, _: bool, _: bool) {}
}

fn regression_run(
    protocol: &str,
    first: &[&str],
    last: &[&str],
) -> (Result<(), crate::RuntimeError>, Vec<String>, usize) {
    let mut artifact = crate::verify_artifact(include_bytes!(
        "../../agent-assembler/tests/golden/default-artifact.json"
    ))
    .unwrap();
    artifact
        .runtime
        .tools
        .retain(|t| t.name == agent_core::tool::UI_REFERENCE);
    let artifact = artifact.finalize();
    let mut registry = crate::ToolRegistry::new();
    registry.register_module("ui-openui", vec![Arc::new(agent_core::tool::UiReference)]);
    let transport = MockTransport::new(vec![
        MockOutcome::Sse(responses_sse(first)),
        MockOutcome::Sse(responses_sse(last)),
    ]);
    let config = crate::RuntimeConfig {
        protocol: Some(protocol.to_owned()),
        base_url: "https://mock.local".into(),
        api_key: "offline".into(),
        model: "test-model".into(),
        ..Default::default()
    };
    let p = HttpProvider::for_test_transport(
        Some(protocol),
        &config.base_url,
        &config.api_key,
        &config.model,
        transport.clone(),
        RetryConfig {
            request_max_retries: 0,
            stream_max_retries: 0,
            base_delay_ms: 0,
        },
    )
    .unwrap();
    let listener = ReviewListener::default();
    let result = crate::run_session(
        &artifact,
        &registry,
        &p,
        &config,
        "hello",
        &listener,
        &CancelToken::new(),
    );
    (
        result,
        listener.ids.into_inner().unwrap(),
        transport.requests().len(),
    )
}
#[test]
fn regression_gemini_session() {
    let (result, ids, requests) = regression_run(
        "gemini",
        &[
            r#"{"candidates":[{"content":{"parts":[{"functionCall":{"name":"get_ui_reference","args":{}}}]}}]}"#,
            r#"{"candidates":[{"content":{"parts":[{"functionCall":{"name":"get_ui_reference","args":{}}}]},"finishReason":"STOP"}]}"#,
        ],
        &[r#"{"candidates":[{"content":{"parts":[{"text":"done"}]},"finishReason":"STOP"}]}"#],
    );

    result.unwrap();
    assert_eq!(ids, ["call_0", "call_1"]);
    assert_eq!(requests, 2);
}
#[test]
fn regression_openai_session() {
    let (result, ids, requests) = regression_run(
        "openai",
        &[
            r#"{"choices":[{"index":0,"delta":{"tool_calls":[{"index":0,"type":"function","function":{"name":"get_ui_reference","arguments":"{}"}}]},"finish_reason":"tool_calls"}]}"#,
        ],
        &[r#"{"choices":[{"index":0,"delta":{"content":"done"},"finish_reason":"stop"}]}"#],
    );

    assert_eq!(result.unwrap_err().code, "E_TOOL_CALL_ID");
    assert!(ids.is_empty() && requests == 1);
}

#[test]
fn invalid_terminal_cannot_silently_replace_visible_text() {
    let transport = MockTransport::new(vec![MockOutcome::Sse(responses_sse(&[
        r#"{"type":"response.output_text.delta","delta":"visible"}"#,
        r#"{"type":"response.completed","response":{"output":[{"type":"message","content":[{"type":"output_text","text":"different"}]}]}}"#,
    ]))]);
    let mut sink = RecordingSink::default();
    let result =
        responses_provider(transport, None).complete(&request(), &CancelToken::new(), &mut sink);
    assert!(matches!(result, Err(ProviderError::Decode(_))));
    assert_eq!(sink.text, "visible");
}
#[test]
fn excessive_retry_after_returns_original_rate_limit() {
    let transport = MockTransport::new(vec![MockOutcome::Error(TransportError::Status {
        status: 429,
        body: "busy".into(),
        retry_after_ms: Some(u64::MAX),
    })]);
    let p = HttpProvider::for_test_transport(
        Some("openai"),
        "https://mock.local",
        "offline",
        "demo",
        transport.clone(),
        RetryConfig::default(),
    )
    .unwrap();
    let err = p
        .complete(
            &request(),
            &CancelToken::new(),
            &mut RecordingSink::default(),
        )
        .unwrap_err();
    assert_eq!(err.retry_after_ms(), Some(u64::MAX));
    assert_eq!(transport.requests().len(), 1);
}
