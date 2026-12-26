use agent_usage::*;
use serde_json::{Value, json};
use std::sync::{Arc, Mutex};

fn tools_fixture() -> Vec<Value> {
    vec![
        json!({"name":"mcp__github__search","description":"search repos","parameters":{"type":"object"}}),
        json!({"name":"Skill","description":"skills:\n<available_skills>foo</available_skills>\n<AVAILABLE_SKILLS>bar</AVAILABLE_SKILLS>","parameters":{"type":"object"}}),
        json!({"name":"ToolSearch","description":"line one\nfoo mcp__server__tool bar\nxmcp__nope\nsecond mcp__baz\nend","parameters":{"type":"object"}}),
        json!({"name":"echo","description":"回显 echo","parameters":{"type":"object","properties":{"text":{"type":"string"}}}}),
    ]
}

fn hidden_user() -> Value {
    json!({
        "type":"message","role":"user",
        "content":[
            {"type":"input_text","text":"问题正文\n<system-reminder data-role=\"user-context\">\n<workspace_state>cwd=/x</workspace_state>\n<other>忽略</other>\n</system-reminder>\n尾巴"},
            {"type":"input_image","image_url":"data:image/png;base64,AAA"},
            {"type":"image_blob_ref","ref":"x"}
        ]
    })
}

fn plain_user() -> Value {
    json!({"type":"message","role":"user","content":"  <system-reminder data-role=\"user-context\">\n<foo>bar</foo>\n</system-reminder>完成"})
}

fn assistant_msg() -> Value {
    json!({"type":"message","role":"assistant","content":[{"type":"output_text","text":"回答内容"}]})
}

fn fn_call() -> Value {
    json!({"type":"function_call","name":"read_file","callId":"call_1","arguments":"{\"path\":\"a.txt\"}"})
}

fn fn_result() -> Value {
    json!({"type":"function_call_result","output":[{"type":"text","text":"文件内容A"},{"type":"text","text":"文件内容B"}]})
}

#[test]
fn weighted_matches_original_code_point_rules() {
    let approx = |left: f64, right: f64| (left - right).abs() < 1e-9;
    assert!(approx(weighted("hello 世界"), 3.9));
    assert!(approx(weighted("你好，世界！123"), 8.3));
    assert!(approx(weighted("😀abc"), 1.45));
    assert_eq!(weighted(""), 0.0);
    assert!(approx(weighted("a\tb\nc\r "), 1.75));
}

#[test]
fn tools_buckets_match_original() {
    let buckets = collect_tools_buckets(&tools_fixture());
    assert!(buckets.tools_chars.contains("\"name\":\"Skill\""));
    assert!(buckets.tools_chars.contains("\"name\":\"ToolSearch\""));
    assert!(buckets.tools_chars.contains("\"name\":\"echo\""));
    assert!(!buckets.tools_chars.contains("<available_skills>"));
    assert!(!buckets.tools_chars.contains("mcp__server__tool"));
    assert!(
        buckets
            .mcp_chars
            .contains("\"name\":\"mcp__github__search\"")
    );
    assert!(buckets.mcp_chars.contains("foo mcp__server__tool bar"));
    assert!(buckets.mcp_chars.contains("second mcp__baz"));
    assert!(!buckets.mcp_chars.contains("xmcp__nope"));
    assert_eq!(
        buckets.skills_chars,
        "<available_skills>foo</available_skills><AVAILABLE_SKILLS>bar</AVAILABLE_SKILLS>"
    );
}

#[test]
fn history_item_chars_match_original() {
    let hidden = collect_history_item_chars(&hidden_user());
    assert_eq!(
        hidden.system_prompt_chars,
        "<workspace_state>cwd=/x</workspace_state>"
    );
    assert_eq!(
        hidden.conversation_chars,
        "问题正文\n<system-reminder data-role=\"user-context\">\n\n<other>忽略</other>\n</system-reminder>\n尾巴"
    );
    assert_eq!(hidden.image_pieces, 2);

    let plain = collect_history_item_chars(&plain_user());
    assert_eq!(plain.system_prompt_chars, "<foo>bar</foo>");
    assert_eq!(
        plain.conversation_chars,
        "  <system-reminder data-role=\"user-context\">\n\n</system-reminder>完成"
    );
    assert_eq!(plain.image_pieces, 0);

    let assistant = collect_history_item_chars(&assistant_msg());
    assert_eq!(assistant.system_prompt_chars, "");
    assert_eq!(assistant.conversation_chars, "回答内容");

    let call = collect_history_item_chars(&fn_call());
    assert_eq!(call.conversation_chars, "");
    let call_json: Value = serde_json::from_str(&call.tools_chars).unwrap();
    assert_eq!(
        call_json,
        json!({
            "type": "function_call",
            "name": "read_file",
            "callId": "call_1",
            "arguments": "{\"path\":\"a.txt\"}"
        })
    );

    let result = collect_history_item_chars(&fn_result());
    assert_eq!(result.conversation_chars, "");
    assert_eq!(result.tools_chars, "文件内容A文件内容B");
}

#[test]
fn usage_by_category_calculation_matches_original() {
    let tools = tools_fixture();
    let history = vec![hidden_user(), assistant_msg(), fn_call(), fn_result()];
    let usage = compute_usage_by_category("你是助手。\n系统提示词", &tools, &history, 1000);
    assert_eq!(
        usage,
        UsageByCategory {
            system_prompt: 54,
            conversation: 441,
            tools: 351,
            mcp: 99,
            skills: 55,
            version: 1,
        }
    );
    assert_eq!(
        compute_usage_by_category("你是助手。\n系统提示词", &tools, &history, 0),
        zero_usage_by_category()
    );

    let first = distribute_with_conservation(
        CategoryEstimates {
            system_prompt: 10.0,
            conversation: 20.0,
            tools: 5.0,
            mcp: 3.0,
            skills: 1.0,
        },
        99,
    );
    assert_eq!(
        first,
        UsageByCategory {
            system_prompt: 25,
            conversation: 51,
            tools: 13,
            mcp: 8,
            skills: 2,
            version: 1,
        }
    );
    let zero = distribute_with_conservation(CategoryEstimates::default(), 42);
    assert_eq!(
        zero,
        UsageByCategory {
            system_prompt: 0,
            conversation: 42,
            tools: 0,
            mcp: 0,
            skills: 0,
            version: 1,
        }
    );
}

#[test]
fn parse_context_usage_validation_matches_extension_rules() {
    let ok = parse_context_usage_by_category(&json!({
        "systemPrompt":1,"tools":2,"skills":3,"mcp":4,"conversation":5,"version":1
    }))
    .unwrap();
    assert_eq!(
        ok,
        UsageByCategory {
            system_prompt: 1,
            conversation: 5,
            tools: 2,
            mcp: 4,
            skills: 3,
            version: 1,
        }
    );
    assert!(
        parse_context_usage_by_category(&json!({
            "systemPrompt":1,"tools":2,"skills":3,"mcp":4,"conversation":5,"version":2
        }))
        .is_none()
    );
    assert!(
        parse_context_usage_by_category(&json!({
            "systemPrompt":0,"tools":0,"skills":0,"mcp":0,"conversation":0,"version":1
        }))
        .is_none()
    );
    assert!(
        parse_context_usage_by_category(&json!({
            "systemPrompt":-1,"tools":2,"skills":3,"mcp":4,"conversation":5,"version":1
        }))
        .is_none()
    );
}

#[test]
fn read_persisted_context_usage_requires_sum_equal_to_context_tokens() {
    let history = vec![
        json!({"type":"message","role":"user","content":"hi"}),
        json!({
            "type":"context-usage","id":"c1","timestamp":1,"contextTokens":100,
            "usageByCategory":{"systemPrompt":10,"conversation":50,"tools":20,"mcp":15,"skills":5,"version":1}
        }),
        json!({
            "type":"context-usage","id":"c2","timestamp":2,"contextTokens":90,
            "usageByCategory":{"systemPrompt":10,"conversation":50,"tools":20,"mcp":15,"skills":5,"version":1}
        }),
    ];
    assert!(
        read_persisted_context_usage(&history).is_none(),
        "最近的条目非法应直接返回 None"
    );
    let valid = vec![history[1].clone()];
    let parsed = read_persisted_context_usage(&valid).unwrap();
    assert_eq!(parsed.context_tokens, 100);
    assert_eq!(parsed.usage_by_category.system_prompt, 10);
    assert_eq!(parsed.usage_by_category.conversation, 50);
}

#[test]
fn parse_usage_from_session_update_matches_extension() {
    let update = json!({
        "sessionUpdate":"usage_update","used":120,"size":128000,
        "_meta":{"codebuddy.ai/usageByCategory":{"systemPrompt":10,"tools":20,"skills":5,"mcp":15,"conversation":70,"version":1}}
    });
    let parsed = parse_usage_from_session_update(&update).unwrap();
    assert_eq!(parsed.input_tokens, Some(120));
    assert_eq!(parsed.output_tokens, Some(0));
    assert_eq!(parsed.last_tokens, Some(120));
    assert_eq!(parsed.context_size, Some(128000));
    let category = parsed.usage_by_category.unwrap();
    assert_eq!(category.system_prompt, 10);
    assert_eq!(category.conversation, 70);

    let cost = parse_usage_from_session_update(&json!({
        "sessionUpdate":"usage_update","used":50,"size":1000,"cost":{"amount":0.25}
    }))
    .unwrap();
    assert_eq!(cost.credit, Some(0.25));

    let size_only = parse_usage_from_session_update(&json!({
        "sessionUpdate":"usage_update","size":8192
    }))
    .unwrap();
    assert_eq!(size_only.input_tokens, Some(0));
    assert_eq!(size_only.last_tokens, None);
    assert_eq!(size_only.context_size, Some(8192));

    let meta_credit = parse_usage_from_session_update(&json!({
        "sessionUpdate":"usage_update","used":10,"_meta":{"usage":{"credit":1.5}}
    }))
    .unwrap();
    assert_eq!(meta_credit.credit, Some(1.5));

    let usage_form = parse_usage_from_session_update(&json!({
        "usage":{"used":33,"size":64000}
    }))
    .unwrap();
    assert_eq!(usage_form.input_tokens, Some(33));
    assert_eq!(usage_form.last_tokens, Some(33));
    assert_eq!(usage_form.output_tokens, Some(0));
    assert_eq!(usage_form.context_size, Some(64000));

    let token_form = parse_usage_from_session_update(&json!({
        "usage":{"input_tokens":11,"output_tokens":7,"last_tokens":11,"cache_read_input_tokens":3,"credit":0.5}
    }))
    .unwrap();
    assert_eq!(token_form.input_tokens, Some(11));
    assert_eq!(token_form.output_tokens, Some(0));
    assert_eq!(token_form.last_tokens, Some(11));
    assert_eq!(token_form.cached_input_tokens, None);
    assert_eq!(token_form.credit, Some(0.5));

    let meta_token_form = parse_usage_from_session_update(&json!({
        "_meta":{"codebuddy.ai/usage":{"inputTokens":12,"outputTokens":8,"lastOutputTokens":4,"cachedInputTokens":2,"cost":0.1}}
    }))
    .unwrap();
    assert_eq!(meta_token_form.input_tokens, Some(12));
    assert_eq!(meta_token_form.output_tokens, Some(8));
    assert_eq!(meta_token_form.last_tokens, Some(12));
    assert_eq!(meta_token_form.last_output_tokens, Some(4));
    assert_eq!(meta_token_form.cached_input_tokens, Some(2));
    assert_eq!(meta_token_form.credit, Some(0.1));

    assert!(
        parse_usage_from_session_update(&json!({"usage":{"inputTokens":0,"outputTokens":0}}))
            .is_none()
    );
    assert!(parse_usage_from_session_update(&json!({"sessionUpdate":"other","foo":1})).is_none());
}

#[test]
fn usage_cache_update_preserves_or_drops_category_by_delta() {
    let mut cache = UsageCache::new();
    let category = UsageByCategory {
        system_prompt: 10,
        conversation: 50,
        tools: 20,
        mcp: 15,
        skills: 5,
        version: 1,
    };
    let first = cache.update(
        "c1",
        &UsageUpdate {
            input_tokens: Some(100),
            output_tokens: Some(10),
            last_tokens: Some(100),
            context_size: Some(8000),
            usage_by_category: Some(category),
            ..Default::default()
        },
        111,
    );
    assert_eq!(first.updated_at, 111);
    assert_eq!(first.usage_by_category.unwrap().conversation, 50);

    // lastTokens 增长 30 → conversation +30
    let second = cache.update(
        "c1",
        &UsageUpdate {
            last_tokens: Some(130),
            ..Default::default()
        },
        222,
    );
    assert_eq!(second.usage_by_category.unwrap().conversation, 80);
    assert_eq!(second.input_tokens, 100);
    assert_eq!(second.context_size, Some(8000));

    // lastTokens 减少 10 → 分类丢弃
    let third = cache.update(
        "c1",
        &UsageUpdate {
            last_tokens: Some(120),
            ..Default::default()
        },
        333,
    );
    assert!(third.usage_by_category.is_none());
    assert_eq!(third.last_tokens, Some(120));

    let fourth = cache.update(
        "c1",
        &UsageUpdate {
            context_size: Some(16000),
            ..Default::default()
        },
        444,
    );
    assert_eq!(fourth.context_size, Some(16000));
    assert_eq!(fourth.last_tokens, Some(120));

    let snapshot = to_context_usage_snapshot("c1", &fourth).unwrap();
    assert_eq!(snapshot.last_tokens, 120);
    assert_eq!(snapshot.context_size, Some(16000));
    assert!(snapshot.usage_by_category.is_none());

    // inputTokens 回退：无 lastTokens 时用 inputTokens>0
    let mut cache2 = UsageCache::new();
    cache2.update(
        "c2",
        &UsageUpdate {
            input_tokens: Some(40),
            output_tokens: Some(2),
            ..Default::default()
        },
        1,
    );
    let snapshot2 = to_context_usage_snapshot("c2", cache2.get("c2").unwrap()).unwrap();
    assert_eq!(snapshot2.last_tokens, 40);
    assert_eq!(snapshot2.context_size, None);
    assert!(
        to_context_usage_snapshot(
            "c3",
            &UsageEntry {
                input_tokens: 0,
                output_tokens: 0,
                last_tokens: None,
                context_size: None,
                last_output_tokens: None,
                cached_input_tokens: None,
                credit: None,
                usage_by_category: None,
                updated_at: 0,
            }
        )
        .is_none()
    );
}

#[derive(Default)]
struct RecordingSink {
    synced: Mutex<Vec<ContextUsageSnapshot>>,
    cleared: Mutex<Vec<String>>,
}

impl ContextUsageSink for RecordingSink {
    fn sync_context_usage(&self, snapshot: &ContextUsageSnapshot) {
        self.synced.lock().unwrap().push(snapshot.clone());
    }
    fn clear_context_usage(&self, conversation_id: &str) {
        self.cleared
            .lock()
            .unwrap()
            .push(conversation_id.to_string());
    }
}

#[test]
fn ingest_update_sets_model_meta_and_projects_snapshot() {
    let sink = Arc::new(RecordingSink::default());
    let mut cache = UsageCache::new();
    let mut update = json!({
        "sessionUpdate":"usage_update","used":120,"size":128000,
        "_meta":{"codebuddy.ai/usageByCategory":{"systemPrompt":10,"tools":20,"skills":5,"mcp":15,"conversation":70,"version":1}}
    });
    assert!(ingest_usage_update(
        &mut cache,
        "conv",
        &mut update,
        Some("deepseek-chat"),
        sink.as_ref(),
        500,
    ));
    assert_eq!(
        update["_meta"]["codebuddy.ai/modelId"],
        json!("deepseek-chat")
    );
    let synced = sink.synced.lock().unwrap();
    assert_eq!(synced.len(), 1);
    assert_eq!(synced[0].conversation_id, "conv");
    assert_eq!(synced[0].last_tokens, 120);
    assert_eq!(synced[0].context_size, Some(128000));
    assert!(synced[0].usage_by_category.is_some());
}

#[test]
fn coalescing_outlet_dedupes_and_flushes_pending() {
    let sink = Arc::new(RecordingSink::default());
    let mut outlet = CoalescingContextUsageOutlet::new(sink.clone(), 250);
    let make = |tokens: i64| ContextUsageSnapshot {
        conversation_id: "c1".to_string(),
        last_tokens: tokens,
        context_size: Some(8000),
        usage_by_category: None,
    };
    // 首次立即发送
    assert_eq!(
        outlet.sync_context_usage(&make(100), 1000),
        CoalesceAction::Sent
    );
    assert_eq!(sink.synced.lock().unwrap().len(), 1);
    // 间隔内相同内容且无 pending → 忽略
    assert_eq!(
        outlet.sync_context_usage(&make(100), 1100),
        CoalesceAction::None
    );
    // 间隔内新内容 → pending + 定时刷新
    assert_eq!(
        outlet.sync_context_usage(&make(120), 1200),
        CoalesceAction::Scheduled(50)
    );
    // 定时器到点发送 pending
    assert!(outlet.on_timer_fired("c1", 1250));
    let synced = sink.synced.lock().unwrap();
    assert_eq!(synced.len(), 2);
    assert_eq!(synced[1].last_tokens, 120);
    drop(synced);
    // clear 通知出口清空
    outlet.clear_context_usage("c1");
    assert_eq!(sink.cleared.lock().unwrap().as_slice(), ["c1"]);
    outlet.dispose();
    assert!(outlet.is_disposed());
}

#[test]
fn incremental_cache_only_accumulates_new_history_and_resets_on_shrink() {
    let mut cache = create_incremental_usage_by_category_cache("req1", Some("main"), "系统", &[]);
    assert_eq!(cache.agent_name, "main");
    assert_eq!(cache.request_id.as_deref(), Some("req1"));
    assert!((cache.system_prompt_weight - 2.4).abs() < 1e-9);

    let first =
        measure_incremental_usage_by_category(&mut cache, &[hidden_user(), assistant_msg()], 500);
    assert_eq!(
        first,
        UsageByCategory {
            system_prompt: 37,
            conversation: 463,
            tools: 0,
            mcp: 0,
            skills: 0,
            version: 1,
        }
    );
    let second = measure_incremental_usage_by_category(
        &mut cache,
        &[hidden_user(), assistant_msg(), fn_call(), fn_result()],
        800,
    );
    assert_eq!(
        second,
        UsageByCategory {
            system_prompt: 48,
            conversation: 603,
            tools: 149,
            mcp: 0,
            skills: 0,
            version: 1,
        }
    );
    // 历史缩短：重置历史累加项后从头累加
    let third = measure_incremental_usage_by_category(&mut cache, &[plain_user()], 300);
    assert_eq!(
        third,
        UsageByCategory {
            system_prompt: 77,
            conversation: 223,
            tools: 0,
            mcp: 0,
            skills: 0,
            version: 1,
        }
    );
    assert_eq!(cache.processed_history_count, 1);
}

#[test]
fn turn_snapshot_event_and_item_match_agent_server_shape() {
    let snapshot = TurnUsageSnapshot {
        context_tokens: 1000,
        model_id: Some("demo-model".to_string()),
        usage_by_category: UsageByCategory {
            system_prompt: 54,
            conversation: 550,
            tools: 242,
            mcp: 99,
            skills: 55,
            version: 1,
        },
    };
    let event = turn_usage_snapshot_event("sess-1", "req-1", &snapshot);
    assert_eq!(event["type"], "agent_event");
    assert_eq!(event["session_id"], "sess-1");
    assert_eq!(event["origin"]["requestId"], "req-1");
    assert_eq!(event["origin"]["rootRequestId"], "req-1");
    assert_eq!(event["event"]["type"], "usage");
    assert_eq!(event["event"]["data"]["contextTokens"], 1000);
    assert_eq!(event["event"]["data"]["modelId"], "demo-model");
    assert_eq!(
        event["event"]["data"]["usageByCategory"]["conversation"],
        550
    );

    let item = turn_usage_snapshot_item(&snapshot, Some("parent-1"), 123);
    assert_eq!(item["type"], "context-usage");
    assert_eq!(item["parentId"], "parent-1");
    assert_eq!(item["timestamp"], 123);
    assert_eq!(item["contextTokens"], 1000);
    assert_eq!(item["usageByCategory"]["systemPrompt"], 54);
    assert!(item["id"].as_str().is_some());

    let built = build_turn_usage_snapshot(
        "你是助手。\n系统提示词",
        &tools_fixture(),
        &[hidden_user(), assistant_msg(), fn_call(), fn_result()],
        Some(1000),
        None,
        Some("demo"),
    )
    .unwrap();
    assert_eq!(built.context_tokens, 1000);
    assert_eq!(built.model_id.as_deref(), Some("demo"));
    assert_eq!(built.usage_by_category.system_prompt, 54);
    assert!(build_turn_usage_snapshot("x", &[], &[], Some(-1), None, None).is_none());
}

#[test]
fn messages_convert_to_history_items_and_credits_aggregate() {
    let messages = vec![
        agent_protocol::Message::user("问题"),
        agent_protocol::Message::assistant_with_tool_calls(
            "思考",
            vec![agent_protocol::ToolCall {
                id: "call_1".to_string(),
                name: "read_file".to_string(),
                arguments: "{\"path\":\"a\"}".to_string(),
            }],
        ),
        agent_protocol::Message::tool_result("call_1", "结果"),
    ];
    let items = history_items_from_messages(&messages);
    assert_eq!(items.len(), 4);
    assert_eq!(items[0]["type"], "message");
    assert_eq!(items[1]["role"], "assistant");
    assert_eq!(items[2]["type"], "function_call");
    assert_eq!(items[2]["callId"], "call_1");
    assert_eq!(items[3]["type"], "function_call_result");
    assert_eq!(items[3]["output"], "结果");

    let history = vec![
        json!({"type":"message","providerData":{"conversationRequestId":"r1","messageId":"m1","rawUsage":{"credit":0.111}}}),
        json!({"type":"message","providerData":{"conversationRequestId":"r1","messageId":"m2","rawUsage":{"credit":0.224}}}),
        json!({"type":"credit-usage","providerData":{"requestId":"r1","stageId":"s1","credit":0.5}}),
        json!({"type":"credit-usage","providerData":{"requestId":"r2","stageId":"s2","credit":-1}}),
    ];
    let credits = collect_request_credits_from_history(&history);
    assert_eq!(credits.get("r1").copied(), Some(0.84));
    assert!(!credits.contains_key("r2"));
}

#[test]
fn session_context_budget_uses_model_capabilities() {
    // 无显式模型且历史非空 → 跳过（避免默认模型闪烁）
    assert_eq!(resolve_session_context_size(false, true, None, None), None);
    let model: agent_models::CustomModel = serde_json::from_value(json!({
        "id":"m","maxInputTokens":200000,
        "contextWindow":{"supportedLengths":[32000,128000],"defaultLength":32000}
    }))
    .unwrap();
    assert_eq!(
        resolve_session_context_size(true, true, Some(&model), None),
        Some(32000)
    );
    assert_eq!(
        resolve_session_context_size(true, false, Some(&model), Some(128000)),
        Some(128000)
    );
    assert_eq!(resolve_session_context_size(true, false, None, None), None);
    let snapshot = build_session_usage_snapshot(Some(120), Some(32000)).unwrap();
    let update = build_session_usage_update(&snapshot, None);
    assert_eq!(update.used, 120);
    assert_eq!(update.size, 32000);
    assert!(build_session_usage_snapshot(Some(-1), Some(32000)).is_none());
    assert!(build_session_usage_snapshot(None, Some(32000)).is_none());
}
