use super::*;
use crate::Request;
use pixelforge_engine::{Cel, Editor, Point};

const SPARK: &str = r##"{"summary":"Spark","commands":[{"op":"pixel","x":1,"y":0,"color":"#ff8800"},{"op":"duplicate_frame"},{"op":"move","dx":1,"dy":0}]}"##;

#[tokio::test]
async fn catalog_paginates_and_retains_supported_efforts() {
    let input = [
        json!({"id":1,"result":{}}),
        json!({"id":2,"result":{"data":[
            {"id":"listed","model":"actual-model","displayName":"Artist","description":"Draw pixels",
             "supportedReasoningEfforts":[{"reasoningEffort":"none"},{"reasoningEffort":"high"}]},
            {"id":"hidden","hidden":true}
        ],"nextCursor":"page2"}}),
        json!({"id":3,"result":{"data":[{"id":"other","supportedReasoningEfforts":[]}],"nextCursor":null}}),
    ].iter().map(|value| format!("{value}\n")).collect::<String>();
    let mut rpc = Rpc {
        reader: input.as_bytes(),
        writer: Vec::new(),
    };
    let models = rpc.models().await.unwrap();
    assert_eq!(models.len(), 2);
    assert_eq!(models[0].id, "actual-model");
    assert_eq!(models[0].name, "Artist");
    assert!(models[0].supports(crate::protocol::Effort::None));
    assert!(!models[0].supports(crate::protocol::Effort::Low));
    assert!(models[1].supports(crate::protocol::Effort::Off));
    assert!(!models[1].supports(crate::protocol::Effort::High));
    let sent = String::from_utf8(rpc.writer).unwrap();
    let requests: Vec<Value> = sent
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    assert_eq!(requests[2]["method"], "model/list");
    assert_eq!(requests[3]["params"]["cursor"], "page2");
    assert!(!sent.contains("thread/start") && !sent.contains("turn/start"));
}

#[tokio::test]
async fn selected_model_and_effort_reach_the_turn_without_changing_provider() {
    let mut replies = handshake();
    replies.extend([
        json!({"id":6,"result":{"turn":{"id":"a"}}}),
        json!({"method":"item/completed","params":{"threadId":"t","turnId":"a","item":{"type":"agentMessage","text":SPARK}}}),
        json!({"method":"turn/completed","params":{"threadId":"t","turn":{"id":"a","status":"completed"}}}),
    ]);
    let input = replies
        .iter()
        .map(|value| format!("{value}\n"))
        .collect::<String>();
    let mut rpc = Rpc {
        reader: input.as_bytes(),
        writer: Vec::new(),
    };
    rpc.propose_with_options(
        Path::new("."),
        "spark",
        &json!({}),
        Some("selected-model"),
        crate::protocol::Effort::XHigh,
    )
    .await
    .unwrap();
    let sent = String::from_utf8(rpc.writer).unwrap();
    let requests: Vec<Value> = sent
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    let thread = requests
        .iter()
        .find(|request| request["method"] == "thread/start")
        .unwrap();
    let turn = requests
        .iter()
        .find(|request| request["method"] == "turn/start")
        .unwrap();
    assert_eq!(thread["params"]["model"], "selected-model");
    assert!(thread["params"].get("modelProvider").is_none());
    assert_eq!(turn["params"]["effort"], "xhigh");
}

fn handshake() -> Vec<Value> {
    vec![
        json!({"id":1,"result":{}}),
        json!({"id":2,"result":{"config":{
            "model_provider":"studio", "model":"studio-art", "model_reasoning_effort":"high",
            "model_providers":{"studio":{"http_headers":{"x-studio":"private"}}},
            "mcp_servers":{"example":{"env":{"key":"private"}}}
        }}}),
        json!({"id":3,"result":{"thread":{"id":"t","modelProvider":"studio","ephemeral":true,"environments":[]},
            "sandbox":{"type":"readOnly","networkAccess":false},"approvalPolicy":"never"}}),
        json!({"method":"thread/started","params":{"thread":{"id":"t"}}}),
        json!({"id":4,"result":{"data":[{"name":"example","runtimeStatus":"disabled"}],"nextCursor":"next-page"}}),
        json!({"id":5,"result":{"data":[{"name":"other","runtimeStatus":"disabled"}],"nextCursor":null}}),
    ]
}

#[tokio::test]
async fn local_server_receives_schema_and_returns_only_final_matching_turn() -> Result<()> {
    let mut editor = Editor::new(Cel::new(4, 2, Point::default())?);
    let before = editor.project();
    let request = Request::new(&editor, "draw\na spark", None)?;
    let (client, server) = tokio::io::duplex(4096);
    let (read, write) = tokio::io::split(client);
    let mut rpc = Rpc {
        reader: BufReader::new(read),
        writer: write,
    };
    let schema = crate::edit_schema();
    let fake_server = async {
        let (read, mut write) = tokio::io::split(server);
        let mut lines = BufReader::new(read).lines();
        let mut replies = handshake();
        replies.extend([
            json!({"id":6,"result":{"turn":{"id":"a"}}}),
            json!({"method":"item/commandExecution/requestApproval","id":"q"}),
            json!({"method":"error","params":{"threadId":"t","turnId":"a","willRetry":true}}),
            json!({"method":"item/completed","params":{"threadId":"t","turnId":"a","item":{"type":"agentMessage","phase":"final_answer","text":SPARK}}}),
            json!({"method":"item/completed","params":{"threadId":"t","turnId":"a","item":{"type":"agentMessage","phase":"commentary","text":"progress"}}}),
            json!({"method":"item/completed","params":{"threadId":"t","turnId":"b","item":{"type":"agentMessage","text":"other turn"}}}),
            json!({"method":"turn/completed","params":{"threadId":"t","turn":{"id":"a","status":"completed"}}}),
        ]);
        for reply in replies {
            if reply.get("result").is_some() {
                let line = lines.next_line().await?.unwrap();
                assert!(!line.contains("private"));
                let request: Value = serde_json::from_str(&line)?;
                assert_eq!(request["id"], reply["id"]);
                let params = &request["params"];
                for key in ["modelProvider", "model", "serviceTier", "effort"] {
                    assert!(params.get(key).is_none(), "overrode Codex {key}");
                }
                match request["method"].as_str().unwrap() {
                    "initialize" => assert_eq!(params["capabilities"]["experimentalApi"], true),
                    "config/read" => {}
                    "mcpServerStatus/list" => {
                        assert_eq!(params["threadId"], "t");
                        if request["id"] == 4 {
                            assert!(params["cursor"].is_null());
                        } else {
                            assert_eq!(params["cursor"], "next-page");
                        }
                    }
                    "thread/start" => {
                        assert_eq!(
                            params["config"],
                            json!({"mcp_servers":{"example":{"enabled":false}}})
                        );
                        assert_eq!(params["environments"], json!([]));
                        assert_eq!(params["approvalPolicy"], "never");
                        assert_eq!(params["sandbox"], "read-only");
                    }
                    "turn/start" => {
                        assert_eq!(params["threadId"], "t");
                        assert_eq!(params["outputSchema"], schema);
                        assert_eq!(params["input"][0]["text"], "draw\na spark");
                    }
                    _ => panic!("unexpected method"),
                }
            }
            write.write_all(format!("{reply}\n").as_bytes()).await?;
            if reply["id"] == 1 || reply["id"] == "q" {
                let msg: Value = serde_json::from_str(&lines.next_line().await?.unwrap())?;
                if reply["id"] == 1 {
                    assert_eq!(msg, json!({"method":"initialized"}));
                } else {
                    assert_eq!(msg, json!({"id":"q","result":{"decision":"decline"}}));
                }
            }
        }
        Ok::<_, anyhow::Error>(())
    };
    let (raw, ()) = timeout(Duration::from_secs(3), async {
        tokio::try_join!(
            rpc.propose(Path::new("."), "draw\na spark", &schema),
            fake_server
        )
    })
    .await??;
    assert_eq!(raw, SPARK);
    let proposal = request.preview(&raw)?;
    assert_eq!(proposal.command_count, 3);
    assert_eq!(proposal.batch.frame_count(), 2);
    assert_eq!(editor.project(), before);
    assert!(editor.accept_batch(proposal.batch)?);
    assert_eq!(editor.frame_count(), 2);
    for (frame, x) in [(0, 1), (1, 2)] {
        let pixel = editor.composite_frame(frame)?.get(Point::new(x, 0));
        assert_eq!(pixel, Some([255, 136, 0, 255]));
    }
    assert!(editor.undo());
    assert_eq!(editor.project(), before);
    Ok(())
}

#[tokio::test]
async fn provider_mismatch_stops_before_sending_the_prompt() {
    let mut replies = handshake();
    replies[2]["result"]["modelProvider"] = json!("openai");
    let input = replies.iter().map(|m| format!("{m}\n")).collect::<String>();
    let mut rpc = Rpc {
        reader: input.as_bytes(),
        writer: Vec::new(),
    };
    let error = rpc
        .propose(Path::new("."), "private artwork", &json!({}))
        .await
        .unwrap_err();
    assert!(error.to_string().contains("different provider"));
    assert!(
        !String::from_utf8(rpc.writer)
            .unwrap()
            .contains("private artwork")
    );
}

#[tokio::test]
async fn blocked_isolation_never_sends_prompt() {
    for unsafe_reply in [3, 4, 5] {
        let mut replies = handshake();
        if unsafe_reply == 3 {
            replies[2]["result"]["thread"]["environments"] = json!([{"environmentId":"local"}]);
        } else {
            replies[unsafe_reply]["result"]["data"][0]["runtimeStatus"] = json!("connected");
        }
        let input = replies.iter().map(|m| format!("{m}\n")).collect::<String>();
        let mut rpc = Rpc {
            reader: input.as_bytes(),
            writer: Vec::new(),
        };
        assert!(
            rpc.propose(Path::new("."), "secret drawing", &json!({}))
                .await
                .is_err()
        );
        assert!(
            !String::from_utf8(rpc.writer)
                .unwrap()
                .contains("secret drawing")
        );
    }
}

#[tokio::test]
async fn rejects_incomplete_failed_empty_and_oversized_messages() {
    let item = json!({"method":"item/completed","params":{"threadId":"t","turnId":"a","item":{"type":"agentMessage","text":SPARK}}});
    let end = json!({"method":"turn/completed","params":{"threadId":"t","turn":{"id":"a","status":"completed"}}});
    for input in [
        format!("{item}\n"),
        format!("{end}\n"),
        format!("{item}\n{end}\n").replace("\"completed\"", "\"failed\""),
        "x".repeat(MAX_MESSAGE as usize + 1),
    ] {
        let mut rpc = Rpc {
            reader: input.as_bytes(),
            writer: Vec::new(),
        };
        assert!(rpc.answer("t", "a").await.is_err());
    }
}
