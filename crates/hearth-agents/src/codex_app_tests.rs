use super::*;
use crate::chat::{Chat, ChatItem};

fn bridge() -> (Arc<Bridge>, mpsc::Receiver<Incoming>) {
    let (tx, rx) = mpsc::channel();
    let tx = Mutex::new(tx);
    let emit: Emit = Arc::new(move |m| {
        let _ = tx.lock().send(m);
    });
    let b = Bridge::new(Arc::new(Mutex::new(None)), emit, true);
    {
        let mut st = b.st.lock();
        st.thread = "t".into();
        st.cwd = "/p".into();
    }
    (b, rx)
}

fn note(b: &Bridge, method: &str, mut params: Value) {
    params["threadId"] = "t".into();
    b.on_message(json!({"method": method, "params": params}));
}

/// The conversation as the UI shows it after these updates.
fn chat(rx: &mpsc::Receiver<Incoming>) -> Chat {
    let mut c = Chat::default();
    for m in rx.try_iter() {
        if let Incoming::Notification { params, .. } = m {
            c.apply(&params["update"]);
        }
    }
    c
}

#[test]
fn messages_stream_once_and_stay_apart() {
    let (b, rx) = bridge();
    for d in ["Hel", "lo"] {
        note(&b, "item/agentMessage/delta", json!({"itemId": "m1", "delta": d}));
    }
    note(&b, "item/completed", json!({"item": {"type": "agentMessage", "id": "m1", "text": "Hello"}}));
    note(&b, "item/completed", json!({"item": {"type": "agentMessage", "id": "m2", "text": "Bye"}}));
    // A subagent's thread stays out.
    b.on_message(json!({"method": "item/agentMessage/delta", "params": {"threadId": "other", "itemId": "x", "delta": "inner"}}));
    let c = chat(&rx);
    assert_eq!(c.items.len(), 1);
    assert!(matches!(&c.items[0], ChatItem::Agent { text, .. } if text == "Hello\n\nBye"));
}

#[test]
fn commands_show_their_script_and_output() {
    let (b, rx) = bridge();
    let mut item = json!({"type": "commandExecution", "id": "c1", "command": "/bin/zsh -lc 'mvn -q test'", "status": "inProgress",
        "commandActions": [{"type": "unknown", "command": "mvn -q test"}], "aggregatedOutput": null});
    note(&b, "item/started", json!({"item": item.clone()}));
    note(&b, "item/commandExecution/outputDelta", json!({"itemId": "c1", "delta": "Tests run: 12\n"}));
    item["status"] = "completed".into();
    note(&b, "item/completed", json!({"item": item}));
    let c = chat(&rx);
    let [ChatItem::Tool { title, kind, status, output, .. }] = c.items.as_slice() else { panic!("{:?}", c.items) };
    assert_eq!((title.as_str(), kind.as_str(), status.as_str(), output.as_str()), ("mvn -q test", "execute", "completed", "Tests run: 12\n"));
}

#[test]
fn file_changes_become_diffs() {
    let d = diffs(&json!({"path": "/p/a.txt", "kind": {"type": "update", "move_path": null},
        "diff": "--- a\n+++ b\n@@ -1,3 +1,3 @@\n one\n-two\n+zwei\n three\n@@ -9 +9,2 @@\n nine\n+--ten\n\\ No newline at end of file\n"}));
    assert_eq!(d.len(), 2);
    assert_eq!((&d[0]["oldText"], &d[0]["newText"]), (&json!("one\ntwo\nthree"), &json!("one\nzwei\nthree")));
    assert_eq!((&d[1]["oldText"], &d[1]["newText"]), (&json!("nine"), &json!("nine\n--ten")));
    let new = diffs(&json!({"path": "/p/b.txt", "kind": {"type": "add"}, "diff": "hi\n"}));
    assert_eq!((&new[0]["oldText"], &new[0]["newText"]), (&Value::Null, &json!("hi\n")));
}

#[test]
fn only_changes_inside_the_project_are_accepted_by_themselves() {
    let c = |p: &str| json!({"changes": [{"path": p, "kind": {"type": "add"}}]});
    assert!(inside(&c("/p/src/a.txt"), "/p") && inside(&c("src/a.txt"), "/p"));
    for bad in ["/other/a.txt", "/p/../x", "/project/a", "../a", ""] {
        assert!(!inside(&c(bad), "/p"), "{bad}");
    }
    assert!(!inside(&json!({"changes": [{"path": "/p/a", "kind": {"type": "update", "move_path": "/x/a"}}]}), "/p"));
    assert!(!inside(&Value::Null, "/p"));
}

#[test]
fn only_plain_journal_calls_skip_the_question() {
    let j = |c: &str| is_journal(&json!({"command": c}));
    assert!(j("/bin/zsh -lc 'hearth-journal step s1 --title \"Read code\" --status done + step s2 --status running'"));
    assert!(j("hearth-journal step s1 --status done"));
    for bad in ["hearth-journal step s1; rm -rf x", "/bin/zsh -lc 'hearth-journal x && ls'", "/bin/zsh -lc 'hearth-journal $(ls)'", "ls", "hearth-journal-x a"] {
        assert!(!j(bad), "{bad}");
    }
}

#[test]
fn approvals_and_questions() {
    let (b, rx) = bridge();
    b.on_message(json!({"id": 7, "method": "item/commandExecution/requestApproval", "params": {"threadId": "t", "itemId": "c1", "command": "/bin/zsh -lc 'rm x'"}}));
    let Incoming::Request { id, method, params } = rx.try_recv().unwrap() else { panic!() };
    assert_eq!((method.as_str(), &params["toolCall"]["title"]), ("session/request_permission", &json!("rm x")));
    assert_eq!(b.st.lock().open[&id.as_u64().unwrap()].0, 7);
    b.respond(&id, json!({"outcome": {"outcome": "selected", "optionId": "allow"}}));
    assert!(b.st.lock().open.is_empty());
    let q = json!({"id": "db", "header": "DB", "question": "Which one?", "isOther": true, "isSecret": false, "options": [{"label": "Postgres", "description": ""}]});
    let (schema, message) = question_form(&[&q]);
    assert_eq!(message, "Which one?");
    assert_eq!(schema["properties"]["db"]["oneOf"][0]["const"], "Postgres");
    assert_eq!((&schema["properties"]["db__other"]["type"], &schema["required"]), (&json!("string"), &json!([])));
}

#[test]
fn turn_results() {
    let (b, _rx) = bridge();
    let end = |turn: Value| {
        let (tx, rx) = mpsc::channel();
        b.st.lock().turn = Some(tx);
        note(&b, "turn/completed", json!({"turn": turn}));
        rx.recv().unwrap()
    };
    assert_eq!(end(json!({"status": "completed"})).unwrap()["stopReason"], "end_turn");
    assert_eq!(end(json!({"status": "interrupted"})).unwrap()["stopReason"], "cancelled");
    assert!(end(json!({"status": "failed", "error": {"message": "401", "codexErrorInfo": "unauthorized"}})).unwrap_err().is_auth_required());
    assert_eq!(end(json!({"status": "failed", "error": {"message": "Limit reached"}})).unwrap_err().message, "Limit reached");
}

/// Against the real CLI: `HEARTH_CODEX=<binary> CODEX_HOME=<dir with a config.toml that names a
/// model provider> cargo test -p hearth-agents codex_live -- --ignored --nocapture`.
#[test]
#[ignore]
fn codex_live() {
    let project = std::env::var("HEARTH_PROJECT").unwrap();
    let launch = hearth_sandbox::Launch {
        executable: std::env::var("HEARTH_CODEX").unwrap(),
        arguments: vec!["-c".into(), "model_reasoning_effort=\"low\"".into(), "app-server".into()],
        environment: std::env::vars().collect(),
        directory: project.clone(),
        sandboxed: std::env::var("HEARTH_NO_SANDBOX").is_err(),
        lease: None,
    };
    let start = |load: bool| {
        let conv = Arc::new(Mutex::new(Chat::default()));
        if load {
            conv.lock().begin_replay();
        }
        let conn: Arc<Mutex<Option<Arc<crate::acp::Connection>>>> = Arc::default();
        let (c2, k2) = (conv.clone(), conn.clone());
        let c = crate::acp::Connection::spawn(
            &launch,
            std::env::temp_dir().join("codex-live.log"),
            hearth_sandbox::AgentKind::Codex,
            move |m| match m {
                Incoming::Notification { params, .. } => {
                    c2.lock().apply(&params["update"]);
                }
                Incoming::Request { id, params, method } => {
                    println!("ASK {method} {}", params["toolCall"]["title"]);
                    c2.lock().notice("ask", params["toolCall"]["title"].as_str().unwrap_or(""));
                    let conn = k2.lock().clone().unwrap();
                    conn.respond(&id, json!({"outcome": {"outcome": "selected", "optionId": "allow"}}));
                }
            },
            |_| {},
        )
        .unwrap();
        *conn.lock() = Some(c.clone());
        println!("{}", c.request("initialize", json!({"clientInfo": {"name": "hearthidea", "title": "HIDE", "version": "0"}}), None).unwrap());
        (c, conv)
    };
    let (c, conv) = start(false);
    let s = c.request("session/new", json!({"cwd": project}), None).unwrap();
    println!("{s}");
    let sid = s["sessionId"].as_str().unwrap().to_string();
    let say = |c: &crate::acp::Connection, t: &str| c.request("session/prompt", json!({"prompt": [{"type": "text", "text": t}]}), None);
    let set = |c: &crate::acp::Connection, id: &str, v: &str| c.request("session/set_config_option", json!({"configId": id, "value": v}), None).unwrap();
    let asks = |conv: &Mutex<Chat>| conv.lock().items.iter().filter(|i| matches!(i, ChatItem::Notice { .. })).count();
    println!("{:?}", say(&c, "RUN"));
    assert_eq!(asks(&conv), 1, "command asks");
    println!("{:?}", say(&c, "PATCH"));
    assert_eq!(asks(&conv), 2, "edit asks");
    set(&c, "mode", "accept-edits");
    println!("{:?}", say(&c, "PATCH"));
    assert_eq!(asks(&conv), 2, "edit accepted");
    println!("{:?}", say(&c, "RUN"));
    assert_eq!(asks(&conv), 3, "command still asks");
    set(&c, "mode", "auto");
    println!("{:?}", say(&c, "RUN"));
    println!("{:?}", say(&c, "PATCH"));
    assert_eq!(asks(&conv), 3, "auto asks nothing");
    // Stop and steer a long command.
    let (c3, t) = (c.clone(), std::thread::spawn({
        let c = c.clone();
        move || c.request("session/prompt", json!({"prompt": [{"type": "text", "text": "SLEEP"}]}), None)
    }));
    std::thread::sleep(Duration::from_secs(2));
    println!("steer {:?}", c3.request("_session/steering", json!({"prompt": [{"type": "text", "text": "more"}]}), None));
    c3.notify("session/cancel", json!({}));
    let r = t.join().unwrap().unwrap();
    assert_eq!(r["stopReason"], "cancelled");
    assert!(!conv.lock().items.iter().any(|i| matches!(i, ChatItem::Tool { status, .. } if status == "in_progress")));
    println!("review {:?}", say(&c, "/review"));
    println!("compact {:?}", say(&c, "/compact"));
    println!("question {:?}", say(&c, "QUESTION"));
    println!("fail {:?}", say(&c, "FAIL"));
    for i in &conv.lock().items {
        println!("  {i:?}");
    }
    println!("usage {:?}", conv.lock().meta.usage);
    c.kill();
    std::thread::sleep(Duration::from_millis(500));
    let (c, conv) = start(true);
    c.request("session/load", json!({"cwd": project, "sessionId": sid}), None).unwrap();
    println!("REPLAY");
    for i in &conv.lock().items {
        println!("  {i:?}");
    }
    assert!(conv.lock().items.iter().any(|i| matches!(i, ChatItem::User { text, .. } if text == "RUN")));
    assert!(conv.lock().items.len() > 3);
    c.kill();
}

/// The whole way through the host and nono: `HEARTH_SUPPORT_DIR=<empty dir>` with
/// `agents/codex/config.toml`, `HEARTH_PROJECT=<dir>`, codex on the PATH.
#[test]
#[ignore]
fn codex_host_live() {
    use crate::host::{AgentHost, EventSink, HostEvent, Purpose};
    struct Quiet;
    impl EventSink for Quiet {
        fn emit(&self, _: HostEvent) {}
    }
    let h = AgentHost::new(Arc::new(Quiet));
    let id = h
        .start(hearth_sandbox::AgentKind::Codex, std::env::var("HEARTH_PROJECT").unwrap(), Purpose::Session, Default::default(), None, true)
        .unwrap();
    let wait = |what: &str, ok: &dyn Fn(&crate::host::ChatView) -> bool| {
        for _ in 0..100 {
            let v = h.chat(&id).unwrap();
            if let Some(ChatItem::Permission { id: item, .. }) = v.items.iter().find(|i| i.is_open()) {
                h.chat_permission(&id, item, Some("allow".into())).unwrap();
            }
            if h.runs()[0].error.is_some() {
                break;
            }
            if ok(&v) {
                return println!("ok {what}");
            }
            std::thread::sleep(Duration::from_millis(200));
        }
        let r = h.runs();
        panic!("{what}: {:#?} {}", h.chat(&id), serde_json::to_string(&r).unwrap());
    };
    let replies = |v: &crate::host::ChatView| v.items.iter().filter(|i| matches!(i, ChatItem::Agent { text, .. } if text.contains("Fertig"))).count();
    wait("connected", &|v| v.meta.connected);
    println!("{}", serde_json::to_string(&h.runs()).unwrap());
    // Nothing said yet: a switch to the terminal and back starts a new conversation.
    h.chat_send(&id, "RUN", vec![]).unwrap();
    wait("command", &|v| !v.meta.busy && replies(v) == 1);
    h.chat_send(&id, "PATCH", vec![]).unwrap();
    wait("patch", &|v| !v.meta.busy && replies(v) == 2);
    for i in h.chat(&id).unwrap().items {
        println!("  {i:?}");
    }
    let sid = h.runs()[0].session_id.clone();
    h.set_chat_mode(&id, false).unwrap();
    std::thread::sleep(Duration::from_secs(6));
    println!("terminal {}", serde_json::to_string(&h.runs()).unwrap());
    assert!(h.runs()[0].is_running && !h.runs()[0].chat);
    h.set_chat_mode(&id, true).unwrap();
    std::thread::sleep(Duration::from_secs(1));
    wait("chat again", &|v| v.meta.connected && replies(v) == 2);
    assert_eq!(h.runs()[0].session_id, sid);
    h.stop(&id);
}

#[test]
fn images_go_along_as_data_urls() {
    let text = json!({"type": "text", "text": "hi"});
    let i = super::input(&json!({"prompt": [{"type": "image", "mimeType": "image/png", "data": "AA"}, text]}));
    assert_eq!(i[0], json!({"type": "image", "url": "data:image/png;base64,AA"}));
    assert_eq!(i[1]["text"], "hi");
}
