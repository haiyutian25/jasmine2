use super::*;
use serde_json::json;
use std::{io::Write, net::TcpListener, sync::Mutex, time::Duration};

#[derive(Default)]
struct Host {
    reviewed: Mutex<Vec<(String, String)>>,
    ran: Mutex<Vec<String>>,
}

impl FfiLinuxHost for Host {
    fn confirm(&self, command: String, purpose: String, control: Arc<FfiLinuxControl>) -> bool {
        assert!(!control.cancelled());
        self.reviewed
            .lock()
            .unwrap()
            .push((command.clone(), purpose));
        command == "pwd"
    }

    fn execute(&self, command: String, control: Arc<FfiLinuxControl>) -> FfiLinuxResult {
        assert!(!control.cancelled());
        self.ran.lock().unwrap().push(command);
        FfiLinuxResult {
            exit_code: 0,
            output: "/root".into(),
        }
    }
}

#[test]
fn linux_is_opt_in_and_still_requires_approval_after_ui_lookup() {
    let socket = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = socket.local_addr().unwrap();
    let server = std::thread::spawn(move || {
        let mut requests = Vec::new();
        let lookup = json!({"choices":[{"delta":{"tool_calls":[{
            "index":0, "id":"doc", "type":"function",
            "function":{"name":UI_REFERENCE, "arguments":"{}"}
        }]},"finish_reason":"tool_calls"}]});
        let call = |index: usize, args: serde_json::Value| {
            json!({"index":index, "id":format!("cmd_{index}"), "type":"function",
                "function":{"name":"linux_shell","arguments":args.to_string()}})
        };
        let commands = json!({"choices":[{"delta":{"tool_calls":[
            call(0, json!({"command":"pwd","purpose":"查看当前目录"})),
            call(1, json!({"command":"id","purpose":"检查用户身份"})),
            call(2, json!({"command":"ls"})),
            call(3, json!({"command":"date","purpose":"  "})),
        ]},
                                         "finish_reason":"tool_calls"}]});
        let done = json!({"choices":[{"delta":{"content":"done"},"finish_reason":"stop"}]});
        for event in [&lookup, &commands, &done, &done] {
            let (mut stream, _) = socket.accept().unwrap();
            requests.push(read_request(&mut stream).1);
            write!(
                stream,
                "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nConnection: close\r\n\r\ndata: {event}\n\ndata: [DONE]\n\n"
            )
            .unwrap();
        }
        requests
    });
    let storage = temp_storage("linux-session");
    let runtime = AgentRuntime::from_bytes(EMBEDDED_ARTIFACT, storage.clone()).unwrap();
    let host = Arc::new(Host::default());
    let mut cards = Vec::new();
    for enabled in [true, false] {
        let request = SessionRequest {
            prompt: "linux_shell".into(),
            conversation_id: None,
            protocol: Some("openai".into()),
            api: None,
            base_url: format!("http://{address}"),
            api_key: "fixture".into(),
            model: "demo".into(),
            reasoning_effort: None,
        };
        let (sender, events) = std::sync::mpsc::channel();
        let listener = Arc::new(ChannelListener { sender });
        let _handle = if enabled {
            runtime.start_linux_session(request, "{}".into(), listener, host.clone())
        } else {
            runtime.start_session(request, listener)
        }
        .unwrap();
        loop {
            match events.recv_timeout(Duration::from_secs(10)).unwrap() {
                SessionEvent::ToolCall(_, name, args) if name == "linux_shell" => {
                    cards.push(serde_json::from_str::<serde_json::Value>(&args).unwrap());
                }
                SessionEvent::Finished => break,
                SessionEvent::Error(code, detail) => panic!("{code}: {detail}"),
                _ => {}
            }
        }
    }
    let requests = server.join().unwrap();
    assert_eq!(
        *host.reviewed.lock().unwrap(),
        [
            ("pwd".into(), "查看当前目录".into()),
            ("id".into(), "检查用户身份".into()),
        ]
    );
    assert_eq!(cards[0]["purpose"], "查看当前目录");
    assert_eq!(cards[1]["purpose"], "检查用户身份");
    assert_eq!(*host.ran.lock().unwrap(), ["pwd"]);
    let reference = "## Dynamic UI (openui-lang)";
    for (i, request) in requests.iter().enumerate() {
        let after_lookup = matches!(i, 1 | 2);
        let system = request["messages"][0]["content"].as_str().unwrap();
        assert_eq!(
            system.matches(reference).count(),
            usize::from(after_lookup),
            "request {i}"
        );
        let tools = request["tools"].as_array().unwrap();
        let offers = |name: &str| tools.iter().any(|t| t["function"]["name"] == name);
        assert_eq!(offers(UI_REFERENCE), !after_lookup);
        assert_eq!(offers("linux_shell"), i != 3);
        assert!(offers("echo"));
    }
    let tool = requests[1]["tools"]
        .as_array()
        .unwrap()
        .iter()
        .find(|tool| tool["function"]["name"] == "linux_shell")
        .unwrap();
    assert_eq!(
        tool["function"]["parameters"]["required"],
        json!(["command", "purpose"])
    );
    let results = requests[2]["messages"].to_string();
    assert!(results.contains("exit_code=0") && results.contains("/root"));
    assert!(results.contains("E_TOOL_CONFIRMATION_REQUIRED"));
    assert!(results.contains("E_TOOL_ARGS"));
    drop(runtime);
    std::fs::remove_dir_all(storage).unwrap();
}
