use std::{
    io::{BufRead, BufReader, Write},
    process::{Child, Command, Stdio},
    sync::mpsc,
    thread,
    time::Duration,
};

use serde_json::{Value, json};

const TIMEOUT: Duration = Duration::from_secs(10);

struct Client {
    child: Child,
    lines: mpsc::Receiver<String>,
    id: u32,
}

impl Drop for Client {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

impl Client {
    fn start(instance: &str) -> Self {
        let mut child = Command::new(env!("CARGO_BIN_EXE_pixelforge-mcp"))
            .env("PIXELFORGE_MCP_INSTANCE", instance)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let reader = BufReader::new(child.stdout.take().unwrap());
        let (tx, lines) = mpsc::channel();
        thread::spawn(move || {
            for line in reader.lines() {
                if tx.send(line.unwrap()).is_err() {
                    break;
                }
            }
        });
        let mut client = Self {
            child,
            lines,
            id: 0,
        };
        client.request(
            "initialize",
            json!({
                "protocolVersion":"2025-11-25", "capabilities":{},
                "clientInfo":{"name":"bridge-test","version":"1"}
            }),
        );
        let hello = client.receive();
        assert_eq!(hello["result"]["protocolVersion"], "2025-11-25");
        assert_eq!(hello["result"]["serverInfo"]["name"], "pixelforge-mcp");
        assert!(hello["result"]["capabilities"]["tools"].is_object());
        client.send(json!({"jsonrpc":"2.0","method":"notifications/initialized"}));
        client
    }

    fn send(&mut self, message: Value) {
        writeln!(self.child.stdin.as_mut().unwrap(), "{message}").unwrap();
    }

    fn request(&mut self, method: &str, params: Value) {
        self.id += 1;
        self.send(json!({"jsonrpc":"2.0","id":self.id,"method":method,"params":params}));
    }

    fn call(&mut self, name: &str, arguments: Value) {
        self.request("tools/call", json!({"name":name,"arguments":arguments}));
    }

    fn receive(&self) -> Value {
        let line = self
            .lines
            .recv_timeout(TIMEOUT)
            .expect("missing stdio reply");
        let response: Value = serde_json::from_str(&line).expect("non-protocol output on stdout");
        assert_eq!(response["jsonrpc"], "2.0");
        assert_eq!(response["id"], self.id);
        response
    }
}

fn check_structured(response: &Value, expected: &Value) {
    let result = &response["result"];
    assert_eq!(result["isError"], false, "{response}");
    assert_eq!(&result["structuredContent"], expected);
    assert_eq!(result["content"][0]["type"], "text");
    let fallback: Value =
        serde_json::from_str(result["content"][0]["text"].as_str().unwrap()).unwrap();
    assert_eq!(&fallback, expected);
}

#[test]
fn advertises_only_six_tools_and_rejects_invalid_arguments_before_connecting() {
    let mut client = Client::start(&format!("schema-{}", std::process::id()));
    client.request("tools/list", json!({}));
    let listing = client.receive();
    let tools = listing["result"]["tools"].as_array().unwrap();
    let expected = [
        ("list_documents", json!([]), None),
        ("inspect_document", json!(["document_id"]), None),
        ("render_preview", json!(["document_id"]), Some("frame")),
        ("get_selection", json!(["document_id"]), Some("offset")),
        (
            "propose_edits",
            json!(["document_id", "revision", "summary", "commands"]),
            None,
        ),
        ("proposal_status", json!(["proposal_id"]), None),
    ];
    assert_eq!(tools.len(), expected.len());
    for (name, required, optional) in expected {
        let tool = tools.iter().find(|t| t["name"] == name).unwrap();
        let schema = &tool["inputSchema"];
        assert_eq!(schema["type"], "object");
        assert_eq!(schema["additionalProperties"], false);
        assert_eq!(schema["required"], required);
        let properties = schema["properties"].as_object().unwrap();
        assert_eq!(
            properties.len(),
            required.as_array().unwrap().len() + usize::from(optional.is_some())
        );
        if let Some(index) = optional {
            assert_eq!(properties[index], json!({"type":"integer","minimum":0}));
        }
        if name == "propose_edits" {
            let edits = pixelforge_ai::edit_schema();
            assert_eq!(properties["commands"], edits["properties"]["commands"]);
            assert_eq!(properties["summary"], edits["properties"]["summary"]);
        }
    }
    for (name, arguments) in [
        ("apply_edits", json!({})),
        ("list_documents", json!({"extra":true})),
        ("list_documents", json!({"tool":"list_documents"})),
        ("inspect_document", json!({"tool":"list_documents"})),
        ("inspect_document", json!({"document_id":1})),
        ("render_preview", json!({"document_id":"doc","frame":null})),
        ("render_preview", json!({"document_id":"doc","frame":1.5})),
        ("get_selection", json!({"document_id":"doc","offset":-1})),
        (
            "propose_edits",
            json!({"document_id":"doc","summary":"test","commands":[]}),
        ),
        ("proposal_status", json!({"proposal_id":"p","accept":true})),
    ] {
        client.call(name, arguments);
        let reply = client.receive();
        assert_eq!(reply["error"]["code"], -32602, "{name} returned {reply}");
    }
}

#[test]
fn no_editor_lists_no_documents_and_explains_how_to_share() {
    let mut client = Client::start(&format!("offline-{}", std::process::id()));
    client.request("tools/call", json!({"name":"list_documents"}));
    check_structured(&client.receive(), &json!({"documents":[]}));
    client.call("inspect_document", json!({"document_id":"doc"}));
    let reply = client.receive();
    assert_eq!(reply["result"]["isError"], true, "{reply}");
    assert!(
        reply["result"]["content"][0]["text"]
            .as_str()
            .unwrap()
            .contains("sharing")
    );
}

#[cfg(any(windows, unix))]
#[test]
fn stdio_round_trips_all_tools_through_an_isolated_editor_pipe() {
    use pixelforge_mcp::{Response, pipe::Server};

    let instance = format!("stdio-{}", std::process::id());
    let (wake, wakes) = mpsc::channel();
    let mut editor = Server::start_named(&instance, move || {
        let _ = wake.send(());
    })
    .unwrap();
    let mut client = Client::start(&instance);
    let mut exchange = |name: &str, mut arguments: Value, response: Response| {
        client.call(name, arguments.clone());
        wakes.recv_timeout(TIMEOUT).expect("missing editor wakeup");
        let incoming = editor.try_recv().unwrap();
        arguments["tool"] = json!(name);
        assert_eq!(serde_json::to_value(incoming.request).unwrap(), arguments);
        incoming.reply.send(response).unwrap();
        client.receive()
    };
    for (name, args, expected) in [
        (
            "list_documents",
            json!({}),
            json!({"documents":[{"document_id":"doc"}]}),
        ),
        (
            "inspect_document",
            json!({"document_id":"doc"}),
            json!({"revision":7}),
        ),
        (
            "get_selection",
            json!({"document_id":"doc","offset":2}),
            json!({"next_offset":4}),
        ),
        (
            "propose_edits",
            json!({
                "document_id":"doc","revision":7,"summary":"New frame","commands":[{"op":"add_frame"}]
            }),
            json!({"proposal_id":"p"}),
        ),
        (
            "proposal_status",
            json!({"proposal_id":"p"}),
            json!({"status":"pending"}),
        ),
    ] {
        let reply = exchange(name, args, Response::Json(expected.clone()));
        check_structured(&reply, &expected);
    }

    // One opaque red pixel.
    let png = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR4nGP4z8DwHwAFAAH/iZk9HQAAAABJRU5ErkJggg==";
    let metadata = json!({"frame":0,"width":1,"height":1});
    let reply = exchange(
        "render_preview",
        json!({"document_id":"doc","frame":0}),
        Response::Preview {
            metadata: metadata.clone(),
            png_base64: png.into(),
        },
    );
    check_structured(&reply, &metadata);
    assert_eq!(
        reply["result"]["content"][1],
        json!({"type":"image","mimeType":"image/png","data":png})
    );

    let error = exchange(
        "proposal_status",
        json!({"proposal_id":"missing"}),
        Response::Error("Unknown proposal".into()),
    );
    assert_eq!(error["result"]["isError"], true);
    assert_eq!(error["result"]["content"][0]["text"], "Unknown proposal");
}
