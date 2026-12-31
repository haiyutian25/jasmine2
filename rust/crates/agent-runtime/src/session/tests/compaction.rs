use super::*;

fn settings() -> RuntimeConfig {
    let mut cfg = config("test");
    cfg.api = Some("responses".into());
    cfg.context_window_tokens = Some(100_000);
    cfg
}

fn turn(
    cfg: &RuntimeConfig,
    provider: &ScriptedProvider,
    history: &[Message],
    prompt: &str,
) -> SessionOutcome {
    let outcome = run_session_with_history_collect(
        &artifact(vec![], vec![], Some(model_decl())),
        &ToolRegistry::new(),
        provider,
        cfg,
        history,
        prompt,
        &RecordingListener::new(),
        None,
        &CancelToken::new(),
    );
    outcome.result.as_ref().unwrap();
    outcome
}

#[test]
fn manual_pin_selection_is_by_position_and_skip_keeps_previous_pins() {
    let history = [
        Message::user("same"),
        Message::user("same"),
        Message::assistant("answer"),
        Message::user(format_summary_text("previous")),
    ];
    let run = |history: &[Message], ids, fail: bool| {
        let listener = RecordingListener::new();
        *listener.pin_choices.lock().unwrap() = ids;
        let provider = if fail {
            ScriptedProvider::new(vec![ChatResponse::default()])
        } else {
            ScriptedProvider::new(vec![final_answer()])
        };
        let result = run_session_with_history_collect(
            &artifact(vec![], vec![], Some(model_decl())),
            &ToolRegistry::new(),
            &provider,
            &settings(),
            history,
            "/compact",
            &listener,
            None,
            &CancelToken::new(),
        );
        assert_eq!(
            listener.pin_prompts.lock().unwrap().as_slice(),
            &[(CompactionReason::Manual, vec![0, 1, 2])]
        );
        assert_eq!(result.result.is_err(), fail);
        result.messages[1..].to_vec()
    };
    let saved = run(&history, Some(vec![1, 2, 3, 999]), false);
    assert_eq!(saved.len(), 4);
    assert!(!saved[0].context.is_pinned());
    assert!(saved[1].context.is_pinned() && saved[2].context.is_pinned());
    assert_eq!(saved[2].role, Role::Assistant);
    assert!(!saved[3].context.is_pinned());
    let same = run(&saved, None, false);
    assert_eq!(same[..3], saved[..3]);
    let unpinned = run(&saved, Some(vec![]), false);
    assert!(unpinned.iter().all(|m| !m.context.is_pinned()));
    assert_eq!(unpinned.len(), 3);
    assert_eq!(run(&saved, Some(vec![]), true), saved);
}

#[test]
fn budget_prompt_excludes_pending_input_and_reuses_choice_during_retry() {
    let mut cfg = settings();
    cfg.initial_context_tokens = Some(95_000);
    let listener = RecordingListener::new();
    *listener.pin_choices.lock().unwrap() = Some(vec![1]);
    let provider = ScriptedProvider::with_outcomes(vec![
        Err(ModelError::ContextWindowExceeded("full".into())),
        Ok(final_answer()),
        Ok(final_answer()),
    ]);
    let result = run_session_with_history_collect(
        &artifact(vec![], vec![], Some(model_decl())),
        &ToolRegistry::new(),
        &provider,
        &cfg,
        &[Message::user("question"), Message::assistant("answer")],
        "next",
        &listener,
        None,
        &CancelToken::new(),
    );
    result.result.unwrap();
    assert_eq!(
        listener.pin_prompts.lock().unwrap().as_slice(),
        &[(CompactionReason::Budget, vec![0, 1])]
    );
    let requests = provider.requests();
    assert_eq!(requests.len(), 3);
    assert!(
        requests[2]
            .messages
            .iter()
            .any(|m| m.context.is_pinned() && m.content == "answer")
    );
    assert_eq!(requests[2].messages.last().unwrap().content, "next");
}

#[test]
fn rejected_upload_is_not_silently_resent_as_text() {
    use agent_protocol::MediaPart;
    use agent_protocol::error::UNKNOWN_INPUT_FILE;
    let mut cfg = settings();
    cfg.model_config = Some(agent_models::CustomModel {
        supports_audio: Some(true),
        supports_images: Some(false),
        ..Default::default()
    });
    cfg.input_media = vec![MediaPart::audio_file("clip")];
    let provider = ScriptedProvider::with_outcomes(vec![
        Err(ModelError::Http {
            status: 404,
            body: UNKNOWN_INPUT_FILE.into(),
        }),
        Ok(final_answer()),
    ]);
    // A hidden image was never sent, so it cannot be the cause of the 404.
    let mut previous = Message::user("previous");
    previous.media.push(MediaPart::ImageFile {
        file_id: "image".into(),
        detail: None,
        width: None,
        height: None,
    });
    let result = run_session_with_history_collect(
        &artifact(vec![], vec![], Some(model_decl())),
        &ToolRegistry::new(),
        &provider,
        &cfg,
        std::slice::from_ref(&previous),
        "listen",
        &RecordingListener::new(),
        None,
        &CancelToken::new(),
    );
    assert!(result.result.is_err());
    assert_eq!(provider.requests().len(), 1);
    assert_eq!(result.messages[1], previous);
    let repaired = result.messages.last().unwrap();
    assert!(repaired.context.incomplete && repaired.media.is_empty());
    assert_eq!(repaired.content, "listen");
    cfg.input_media.clear();
    turn(&cfg, &provider, &result.messages, "next");
    assert!(
        provider.requests()[1]
            .messages
            .iter()
            .all(|m| !m.media.iter().any(MediaPart::is_audio))
    );
}

#[test]
fn auto_summary_keeps_pins_and_protects_the_whole_new_input() {
    let mut cfg = settings();
    cfg.initial_context_tokens = Some(90_000);
    cfg.input_context = vec![Message::standalone_tool_output("plan", "new plan")];
    let p = ScriptedProvider::new(vec![
        ChatResponse {
            content: "notes".into(),
            ..final_answer()
        },
        ChatResponse {
            usage: Some(TokenUsage {
                prompt_tokens: 80_000,
                ..Default::default()
            }),
            ..final_answer()
        },
    ]);
    let mut pin = Message::user("pin");
    pin.context = agent_protocol::ContextMetadata::pinned();
    let history = [
        pin.clone(),
        Message::user("old"),
        Message::assistant("reply"),
    ];
    let result = turn(&cfg, &p, &history, "next");
    let requests = p.requests();
    assert_eq!(requests.len(), 2);
    assert_eq!(&requests[0].messages[1..4], &history);
    assert_eq!(requests[0].messages[4].content, SUMMARIZATION_PROMPT);
    let submitted = &requests[1].messages;
    assert_eq!(submitted.len(), 6);
    assert_eq!(submitted[1], pin);
    assert_eq!(submitted[2].content, "old");
    assert_eq!(submitted[3].content, format_summary_text("notes"));
    assert_eq!(submitted[4], cfg.input_context[0]);
    assert_eq!(submitted[5].content, "next");
    assert_eq!(result.latest_usage.unwrap().prompt_tokens, 80_000);
}

#[test]
fn protected_host_update_replaces_stale_context_after_summary() {
    let mut cfg = settings();
    cfg.initial_context_tokens = Some(90_000);
    let mut previous = Message::system("previous directory");
    previous.context.kind = ContextKind::Initial;
    previous.context.key = Some("cwd".into());
    let mut current = previous.clone();
    current.content = "current directory".into();
    cfg.input_context = vec![current.clone()];
    let p = ScriptedProvider::new(vec![
        ChatResponse {
            content: "notes".into(),
            ..final_answer()
        },
        final_answer(),
    ]);
    turn(&cfg, &p, &[previous, Message::user("old")], "query");
    let requests = p.requests();
    assert_eq!(requests.len(), 2);
    let submitted = &requests[1].messages;
    assert_eq!(submitted.len(), 5);
    assert_eq!(submitted[1].content, "old");
    assert_eq!(submitted[2].content, format_summary_text("notes"));
    assert_eq!(submitted[3], current);
    assert_eq!(submitted[4].content, "query");
}

#[test]
fn command_with_structured_input_is_a_regular_user_message() {
    let mut cfg = settings();
    cfg.pin_input = true;
    let p = ScriptedProvider::new(vec![final_answer()]);
    let result = turn(&cfg, &p, &[], "/compact");
    assert_eq!(p.requests().len(), 1);
    assert_eq!(result.messages[1].content, "/compact");
    assert!(result.messages[1].context.is_pinned());
}

#[test]
fn summary_retry_never_sends_an_empty_history() {
    let mut call = Message::assistant("");
    call.tool_calls = tool_call("last", "{}").tool_calls;
    let history = vec![call, Message::tool_result("last", "output")];
    let provider = ScriptedProvider::with_outcomes(vec![
        Err(ModelError::ContextWindowExceeded("too large".into())),
        Ok(final_answer()),
    ]);
    let sink = Snapshots::default();
    let listener = RecordingListener::new();
    let result = run_session_with_history_persisting(
        &artifact(vec![], vec![], Some(model_decl())),
        &ToolRegistry::new(),
        &provider,
        &settings(),
        history.clone(),
        "/compact",
        &listener,
        None,
        &CancelToken::new(),
        &sink,
    );
    assert_eq!(result.result.unwrap_err().code, "E_MODEL_CONTEXT_LIMIT");
    assert_eq!(&result.messages[1..], &history);
    assert_eq!(provider.requests().len(), 1);
    assert!(sink.0.lock().unwrap().is_empty());
    let events = listener.compactions.lock().unwrap();
    assert_eq!(events.last().unwrap().phase, CompactionPhase::Failed);
}

#[test]
fn failed_summary_commit_stops_before_answering() {
    struct FailingStore;
    impl HistorySink for FailingStore {
        fn on_messages(&self, _: &[Message]) {}
        fn commit_context(&self, _: &[Message]) -> Result<(), RuntimeError> {
            Err(RuntimeError::new("E_CONVERSATION_SAVE", "write failed"))
        }
    }
    let mut cfg = settings();
    cfg.initial_context_tokens = Some(90_000);
    let history = vec![Message::user("original"), Message::assistant("answer")];
    let provider = ScriptedProvider::new(vec![final_answer()]);
    let listener = RecordingListener::new();
    let result = run_session_with_history_persisting(
        &artifact(vec![], vec![], Some(model_decl())),
        &ToolRegistry::new(),
        &provider,
        &cfg,
        history.clone(),
        "next",
        &listener,
        None,
        &CancelToken::new(),
        &FailingStore,
    );
    assert_eq!(result.result.unwrap_err().code, "E_CONVERSATION_SAVE");
    assert_eq!(&result.messages[1..3], &history);
    assert_eq!(result.messages[3].content, "next");
    assert_eq!(provider.requests().len(), 1);
    let events = listener.compactions.lock().unwrap();
    let last = events.last().unwrap();
    assert_eq!(last.phase, CompactionPhase::Failed);
    assert!(last.summary.is_none() && last.after_tokens.is_none());
}

#[test]
fn manual_command_only_sends_a_normal_summary_prompt() {
    let p = ScriptedProvider::new(vec![ChatResponse {
        content: "notes".into(),
        ..final_answer()
    }]);
    let result = turn(
        &settings(),
        &p,
        &[Message::user("original"), Message::assistant("answer")],
        "/compact",
    );
    let requests = p.requests();
    assert_eq!(requests.len(), 1);
    let request = &requests[0];
    assert!(request.tools.is_empty());
    assert_eq!(
        request.messages.last().unwrap().content,
        SUMMARIZATION_PROMPT
    );
    assert!(request.messages.iter().all(|m| m.content != "/compact"));
    assert_eq!(
        result.messages.last().unwrap().content,
        format_summary_text("notes")
    );
    assert!(result.latest_usage.is_none());
}
