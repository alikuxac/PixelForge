//! Run alone with --ignored on an interactive Windows desktop. This exercises
//! the real OS event loop, including redraws after the window goes idle.
use super::*;
use pixelforge_mcp::pipe::HttpEndpoint;
use std::{os::windows::process::CommandExt, process::Command, thread};
use winit::platform::windows::EventLoopBuilderExtWindows;

fn visible() -> bool {
    // A helper owned by a graphics driver can also become MainWindowHandle.
    let output = Command::new("powershell.exe")
        .args([
            "-NoProfile",
            "-NonInteractive",
            "-Command",
            &format!("(Get-Process -Id {}).MainWindowTitle", std::process::id()),
        ])
        .creation_flags(0x08000000)
        .output()
        .unwrap();
    assert!(output.status.success());
    let title = String::from_utf8_lossy(&output.stdout);
    eprintln!("Editor visibility check {title:?}");
    title.contains("PixelForge")
}

async fn invoke(endpoint: &HttpEndpoint, name: &str, args: Value) -> Value {
    let response = reqwest::Client::builder().no_proxy().timeout(Duration::from_secs(5)).build().unwrap()
        .post(&endpoint.url).bearer_auth(&endpoint.token)
        .header("Accept", "application/json, text/event-stream")
        .header("MCP-Protocol-Version", "2025-11-25")
        .json(&json!({"jsonrpc":"2.0", "id":1, "method":"tools/call", "params":{"name":name, "arguments":args}}))
        .send().await.unwrap().error_for_status().unwrap().json::<Value>().await.unwrap();
    assert!(
        response["result"]["structuredContent"].is_object(),
        "{response}"
    );
    response["result"]["structuredContent"].clone()
}

async fn exercise(endpoint: HttpEndpoint) {
    let hidden = !visible();
    let listed = invoke(&endpoint, "list_documents", json!({})).await;
    let id = &listed["documents"][0]["document_id"];
    let info = invoke(&endpoint, "inspect_document", json!({"document_id":id})).await;
    let proposal = invoke(
        &endpoint,
        "propose_edits",
        json!({
            "document_id":id,"revision":info["revision"],"summary":"Background edit",
            "commands":[{"op":"pixel","x":1,"y":1,"color":"#ff8800"}]
        }),
    )
    .await;
    assert_eq!(proposal["status"], "pending");
    let status = invoke(
        &endpoint,
        "proposal_status",
        json!({"proposal_id":proposal["proposal_id"]}),
    )
    .await;
    assert_eq!(status["status"], "pending");
    assert!(hidden && !visible());
}

struct Probe {
    app: PixelForgeApp,
    visibility: Option<thread::JoinHandle<bool>>,
    client: Option<thread::JoinHandle<()>>,
    restored: std::sync::Arc<std::sync::atomic::AtomicBool>,
}

impl eframe::App for Probe {
    fn update(&mut self, ctx: &egui::Context, _: &mut eframe::Frame) {
        self.app.show(ctx);
        if self.client.is_none() {
            let Some(check) = self.visibility.as_ref() else {
                self.visibility = Some(thread::spawn(|| {
                    thread::sleep(Duration::from_millis(500));
                    visible()
                }));
                ctx.request_repaint_after(Duration::from_millis(100));
                return;
            };
            if !check.is_finished() {
                ctx.request_repaint_after(Duration::from_millis(100));
                return;
            }
            assert!(self.visibility.take().unwrap().join().unwrap());
            if self.restored.load(std::sync::atomic::Ordering::Acquire) {
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                return;
            }
            let endpoint = share_http(&mut self.app, ctx);
            self.app.hide_window(ctx);
            assert!(
                self.app.sharing.tray.is_some(),
                "{}",
                self.app.sharing.notice
            );
            let context = ctx.clone();
            self.client = Some(thread::spawn(move || {
                thread::sleep(Duration::from_secs(1));
                let result = std::panic::catch_unwind(|| {
                    tokio::runtime::Builder::new_current_thread()
                        .enable_all()
                        .build()
                        .unwrap()
                        .block_on(exercise(endpoint));
                });
                tray::request_restore(&context);
                if let Err(err) = result {
                    std::panic::resume_unwind(err);
                }
            }));
        } else if self.app.sharing.tray.is_none() {
            self.client.take().unwrap().join().unwrap();
            assert!(!self.app.dirty());
            assert!(
                self.app
                    .sharing
                    .session
                    .as_ref()
                    .unwrap()
                    .document
                    .pending
                    .is_some()
            );
            self.app.decide_mcp(Decision::Reject);
            self.restored
                .store(true, std::sync::atomic::Ordering::Release);
            ctx.request_repaint_after(Duration::from_millis(150));
        }
    }
}

#[test]
#[ignore = "requires an interactive Windows desktop and DirectX 12"]
fn native_hidden_mcp() {
    let restored = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let flag = restored.clone();
    let options = eframe::NativeOptions {
        event_loop_builder: Some(Box::new(|builder| {
            builder.with_any_thread(true);
        })),
        ..Default::default()
    };
    crate::run_native(
        "PixelForge MCP test",
        options,
        Box::new(move |_| {
            Ok(Box::new(Probe {
                app: PixelForgeApp::new([8, 8]),
                visibility: None,
                client: None,
                restored: flag,
            }))
        }),
    )
    .unwrap();
    assert!(restored.load(std::sync::atomic::Ordering::Acquire));
}
