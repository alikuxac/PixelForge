use super::*;
use crate::{
    panels,
    tests::{bounds, click, frame},
};
use base64::{Engine, engine::general_purpose::STANDARD};
use pixelforge_engine::{Edit, Point, Selection};
use serde_json::Value;
use std::{
    io::Cursor,
    time::{Duration, Instant},
};

#[cfg(windows)]
mod native;

fn share_http(app: &mut PixelForgeApp, ctx: &egui::Context) -> pixelforge_mcp::pipe::HttpEndpoint {
    let repaint = ctx.clone();
    let server = Server::start_named_with_http(&Uuid::new_v4().to_string(), move || {
        repaint.request_repaint()
    })
    .unwrap();
    let endpoint = server.http_endpoint().unwrap().clone();
    app.sharing.session = Some(Session {
        server,
        document: SharedDocument::new(app),
    });
    app.sharing.open = true;
    endpoint
}

#[test]
fn compact_http_controls_copy_only_the_requested_value_and_stop_sharing() {
    use egui::{Event, Modifiers, OutputCommand, PointerButton};
    let mut app = PixelForgeApp::new([8, 8]);
    let ctx = egui::Context::default();
    panels::theme(&ctx);
    let size = [820., 560.];
    let endpoint = share_http(&mut app, &ctx);
    for (label, expected) in [("Copy URL", endpoint.url), ("Copy token", endpoint.token)] {
        frame(&mut app, &ctx, size, vec![]);
        let output = frame(&mut app, &ctx, size, vec![]);
        let pos = bounds(&output, label).center();
        assert!(pos.x < size[0] && pos.y < size[1]);
        assert!(!output.shapes.iter().any(|s| matches!(&s.shape,egui::Shape::Text(t) if label == "Copy token" && t.galley.text().contains(&expected))));
        let mouse = |pressed| Event::PointerButton {
            pos,
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        };
        frame(
            &mut app,
            &ctx,
            size,
            vec![Event::PointerMoved(pos), mouse(true)],
        );
        let output = frame(&mut app, &ctx, size, vec![mouse(false)]);
        assert!(
            matches!(output.platform_output.commands.as_slice(), [OutputCommand::CopyText(value)] if value == &expected)
        );
    }
    #[cfg(any(windows, target_os = "macos"))]
    assert!(bounds(&frame(&mut app, &ctx, size, vec![]), "Hide window").right() < size[0]);
    press(&mut app, &ctx, size, "Stop sharing");
    assert!(app.sharing.session.is_none());
}

#[test]
fn changing_the_palette_preset_expires_a_pending_review() {
    let mut app = PixelForgeApp::new([8, 8]);
    let ctx = egui::Context::default();
    let mut doc = SharedDocument::new(&app);
    let request = edits(&doc);
    let result = value(call(&app, &mut doc, request));
    let id = result["proposal_id"].as_str().unwrap();
    let size = [1160., 780.];
    press(&mut app, &ctx, size, "Studio");
    press(&mut app, &ctx, size, "Lagoon");
    doc.sync(&app.editor, app.colors.palette_key());
    assert_eq!(value(doc.status(id))["status"], "outdated");
    assert!(!app.dirty());
}

fn value(response: Response) -> Value {
    let Response::Json(value) = response else {
        panic!("Expected JSON, got {response:?}");
    };
    value
}

fn call(app: &PixelForgeApp, doc: &mut SharedDocument, request: Request) -> Response {
    doc.sync(&app.editor, app.colors.palette_key());
    let (reply, mut answer) = oneshot::channel();
    doc.handle(app, &egui::Context::default(), Incoming { request, reply });
    let deadline = Instant::now() + Duration::from_secs(5);
    while answer.is_empty() {
        doc.finish_job();
        assert!(Instant::now() < deadline && !answer.is_terminated());
        std::thread::yield_now();
    }
    answer.try_recv().unwrap()
}

fn edits(doc: &SharedDocument) -> Request {
    Request::ProposeEdits {
        document_id: doc.id.clone(),
        revision: doc.revision,
        summary: "Animate a spark".into(),
        commands: vec![
            json!({"op":"pixel","x":1,"y":0,"color":"#ff8800"}),
            json!({"op":"duplicate_frame"}),
            json!({"op":"move","dx":1,"dy":0}),
            json!({"op":"duration","ms":200}),
        ],
    }
}

fn press(app: &mut PixelForgeApp, ctx: &egui::Context, size: [f32; 2], label: &str) {
    frame(app, ctx, size, vec![]);
    let output = frame(app, ctx, size, vec![]);
    let rect = bounds(&output, label);
    assert!(
        rect.right() < size[0] && rect.bottom() < size[1],
        "{label} at {rect:?}"
    );
    click(app, ctx, size, rect.center());
}

#[cfg(not(feature = "builtin-ai"))]
#[test]
fn coming_soon_is_inert_and_mcp_stays_accessible() {
    let ctx = egui::Context::default();
    panels::theme(&ctx);
    let mut app = PixelForgeApp::new([8, 8]);
    let size = [820., 560.];
    press(&mut app, &ctx, size, "AI · Coming soon");
    let output = frame(&mut app, &ctx, size, vec![]);
    bounds(&output, "COLORS");
    assert!(!app.sharing.open && app.sharing.session.is_none());
    press(&mut app, &ctx, size, "MCP");
    press(&mut app, &ctx, size, "AI · Coming soon");
    bounds(&frame(&mut app, &ctx, size, vec![]), "Share this document");
    assert!(app.sharing.open && app.sharing.session.is_none());
    let endpoint = share_http(&mut app, &ctx);
    press(&mut app, &ctx, size, "AI · Coming soon");
    let session = app.sharing.session.as_ref().unwrap();
    assert_eq!(session.server.http_endpoint().unwrap().url, endpoint.url);
    press(&mut app, &ctx, size, "Stop sharing");
    assert!(app.sharing.session.is_none());
}

#[test]
fn sharing_starts_off_and_the_panel_discloses_forwarding_before_consent() {
    let mut app = PixelForgeApp::new([8, 8]);
    let ctx = egui::Context::default();
    panels::theme(&ctx);
    let size = [820., 560.];
    press(&mut app, &ctx, size, "MCP");
    let output = frame(&mut app, &ctx, size, vec![]);
    assert!(output.shapes.iter().any(
        |s| matches!(&s.shape, egui::Shape::Text(t) if t.galley.text().contains("forward artwork"))
    ));
    assert!(bounds(&output, "Share this document").bottom() < 530.);
    assert!(app.sharing.session.is_none());
}

#[test]
fn inspection_and_png_use_unsaved_artwork_and_preserve_navigation() {
    let mut app = PixelForgeApp::new([8, 8]);
    app.apply(Edit::AddLayer);
    app.apply(Edit::RenameLayer("spark".into()));
    app.apply(Edit::SetDuration(330));
    app.apply(Edit::AddFrame);
    app.apply(Edit::SetDuration(140));
    app.apply(Edit::Draw(vec![pixelforge_engine::Command::Fill {
        at: Point::default(),
        color: [1, 2, 3, 255],
        tolerance: 0,
    }]));
    app.colors.custom.push([7, 6, 5, 4]);
    let mut doc = SharedDocument::new(&app);
    let document_id = doc.id.clone();
    let listed = value(call(&app, &mut doc, Request::ListDocuments {}));
    assert_eq!(
        listed["documents"],
        json!([{"document_id":document_id,"name":"Untitled","unsaved":true}])
    );
    let info = value(call(
        &app,
        &mut doc,
        Request::InspectDocument {
            document_id: document_id.clone(),
        },
    ));
    assert_eq!(info["width"], 8);
    assert_eq!(info["layers"][1]["name"], "spark");
    assert_eq!(info["frames"][0]["duration_ms"], 330);
    assert_eq!(info["active_frame"], 1);
    assert_eq!(info["palette"][0], "#07060504");
    assert_eq!(info["palette_total"], 25);
    assert_eq!(info["palette_truncated"], false);
    let before = app.editor.project();
    for (frame, expected) in [(Some(0), [0; 4]), (None, [1, 2, 3, 255])] {
        let result = call(
            &app,
            &mut doc,
            Request::RenderPreview {
                document_id: document_id.clone(),
                frame,
            },
        );
        let Response::Preview {
            metadata,
            png_base64,
        } = result
        else {
            panic!()
        };
        assert_eq!(metadata["revision"], info["revision"]);
        let png = pixelforge_formats::import_png(Cursor::new(STANDARD.decode(png_base64).unwrap()))
            .unwrap();
        assert_eq!(png.canvas_size(), [8, 8]);
        assert_eq!(png.cel().get(Point::default()), Some(expected));
    }
    assert!(matches!(
        call(
            &app,
            &mut doc,
            Request::RenderPreview {
                document_id,
                frame: Some(2)
            }
        ),
        Response::Error(_)
    ));
    assert_eq!(app.editor.project(), before);
}

#[test]
fn inspection_reports_when_a_large_palette_is_truncated() {
    let mut app = PixelForgeApp::new([8, 8]);
    app.colors.custom = (0..300).map(|i| [i as u8, 1, 2, 255]).collect();
    let mut doc = SharedDocument::new(&app);
    let document_id = doc.id.clone();
    let info = value(call(
        &app,
        &mut doc,
        Request::InspectDocument { document_id },
    ));
    assert_eq!(info["palette"].as_array().unwrap().len(), 256);
    assert_eq!(info["palette_total"], 324);
    assert_eq!(info["palette_truncated"], true);
}

#[test]
fn selection_reads_only_the_mask_and_pages_off_canvas_pixels() {
    let mut app = PixelForgeApp::new([3, 2]);
    let mut doc = SharedDocument::new(&app);
    let query = |doc: &mut SharedDocument, app: &PixelForgeApp, offset| {
        let document_id = doc.id.clone();
        value(call(
            app,
            doc,
            Request::GetSelection {
                document_id,
                offset,
            },
        ))
    };
    let empty = query(&mut doc, &app, None);
    assert_eq!(empty["selection"], Value::Null);
    assert_eq!(empty["pixels"], json!([]));
    app.apply(Edit::Draw(vec![pixelforge_engine::Command::Line {
        from: Point::default(),
        to: Point::new(1, 0),
        color: [255, 0, 0, 255],
    }]));
    let wand = app.editor.wand(Point::new(0, 1), 0).unwrap();
    app.select(Some(wand));
    let page = query(&mut doc, &app, None);
    assert_eq!(page["pixels"].as_array().unwrap().len(), 4);
    assert_eq!(page["pixels"][0], json!([2, 0, "#00000000"]));
    app.select(Some(
        Selection::rectangle(Point::new(-2048, 0), Point::new(1, 0)).unwrap(),
    ));
    let page = query(&mut doc, &app, None);
    assert_eq!(page["pixels"][0][0], -2048);
    assert_eq!(page["pixels"].as_array().unwrap().len(), 2048);
    assert_eq!(page["next_offset"], 2048);
    let page = query(&mut doc, &app, Some(2048));
    assert_eq!(
        page["pixels"],
        json!([[0, 0, "#FF0000FF"], [1, 0, "#FF0000FF"]])
    );
    assert_eq!(page["next_offset"], Value::Null);
}

#[test]
fn invalid_stale_and_misdirected_requests_leave_history_and_artwork_untouched() {
    let mut app = PixelForgeApp::new([8, 8]);
    app.apply(Edit::AddLayer);
    app.history(false);
    let mut doc = SharedDocument::new(&app);
    let before = app.editor.project();
    let original_revision = app.editor.revision();
    for invalid in [
        json!({"op":"accept"}),
        json!({"op":"duration","ms":0}),
        json!({"op":"fill","x":8,"y":0,"color":"#FF0000"}),
        json!({"op":"add_frame","extra":1}),
    ] {
        let mut proposal = edits(&doc);
        if let Request::ProposeEdits {
            ref mut commands, ..
        } = proposal
        {
            commands.push(invalid);
        }
        assert!(matches!(call(&app, &mut doc, proposal), Response::Error(_)));
        assert!(doc.pending.is_none());
    }
    let wrong = SharedDocument::new(&app);
    for request in [
        edits(&wrong),
        Request::InspectDocument {
            document_id: wrong.id.clone(),
        },
        Request::GetSelection {
            document_id: wrong.id.clone(),
            offset: None,
        },
        Request::RenderPreview {
            document_id: wrong.id,
            frame: None,
        },
        Request::ProposalStatus {
            proposal_id: "missing".into(),
        },
    ] {
        assert!(matches!(call(&app, &mut doc, request), Response::Error(_)));
    }
    let stale = edits(&doc);
    app.select_all();
    assert!(matches!(call(&app, &mut doc, stale), Response::Error(_)));
    assert_eq!(app.editor.revision(), original_revision);
    assert!(app.editor.can_redo() && !app.editor.can_undo());
    assert_eq!(app.editor.project(), before);
}

#[test]
fn changes_during_work_and_abandoned_calls_cannot_create_a_review() {
    let mut app = PixelForgeApp::new([8, 8]);
    let mut doc = SharedDocument::new(&app);
    for abandon in [false, true] {
        let (reply, answer) = oneshot::channel();
        doc.handle(
            &app,
            &egui::Context::default(),
            Incoming {
                request: edits(&doc),
                reply,
            },
        );
        if abandon {
            drop(answer);
        } else {
            app.colors.custom.push([5; 4]);
        }
        doc.sync(&app.editor, app.colors.palette_key());
        let deadline = Instant::now() + Duration::from_secs(5);
        while doc.job.is_some() {
            doc.finish_job();
            assert!(Instant::now() < deadline);
            std::thread::yield_now();
        }
        assert!(doc.pending.is_none());
        assert!(!app.editor.can_undo());
    }
}

#[cfg(any(windows, unix))]
mod local_transport {
    use super::*;
    use crate::files::Replace;
    use pixelforge_mcp::pipe::call_named;

    fn share(app: &mut PixelForgeApp, ctx: &egui::Context) -> String {
        let instance = Uuid::new_v4().to_string();
        let repaint = ctx.clone();
        app.sharing.session = Some(Session {
            server: Server::start_named(&instance, move || repaint.request_repaint()).unwrap(),
            document: SharedDocument::new(app),
        });
        instance
    }

    fn exchange(
        app: &mut PixelForgeApp,
        ctx: &egui::Context,
        name: &str,
        request: Request,
    ) -> Response {
        let name = name.to_owned();
        let client = std::thread::spawn(move || {
            tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .unwrap()
                .block_on(call_named(&name, request))
                .unwrap()
        });
        while !client.is_finished() {
            app.poll_mcp(ctx);
            std::thread::sleep(Duration::from_millis(1));
        }
        client.join().unwrap()
    }

    fn doc(app: &PixelForgeApp) -> &SharedDocument {
        &app.sharing.session.as_ref().unwrap().document
    }

    fn propose(app: &mut PixelForgeApp, ctx: &egui::Context, instance: &str) -> String {
        let document_id = doc(app).id.clone();
        let info = value(exchange(
            app,
            ctx,
            instance,
            Request::InspectDocument { document_id },
        ));
        assert_eq!(info["revision"], doc(app).revision);
        let result = value(exchange(app, ctx, instance, edits(doc(app))));
        assert_eq!(result["status"], "pending");
        result["proposal_id"].as_str().unwrap().to_owned()
    }

    #[test]
    fn pipe_proposals_require_review_and_apply_as_one_undo_step() {
        for size in [[820., 560.], [1160., 780.]] {
            let mut app = PixelForgeApp::new([8, 8]);
            let ctx = egui::Context::default();
            panels::theme(&ctx);
            let name = share(&mut app, &ctx);
            let original = app.editor.project();
            let submit = |app: &mut PixelForgeApp| propose(app, &ctx, &name);
            let press = |app: &mut PixelForgeApp, label| press(app, &ctx, size, label);
            let status = |app: &mut PixelForgeApp, proposal_id| {
                value(exchange(
                    app,
                    &ctx,
                    &name,
                    Request::ProposalStatus { proposal_id },
                ))["status"]
                    .clone()
            };
            let id = submit(&mut app);
            assert_eq!(status(&mut app, id.clone()), "pending");
            let duplicate = edits(doc(&app));
            assert!(matches!(
                exchange(&mut app, &ctx, &name, duplicate),
                Response::Error(_)
            ));
            press(&mut app, "MCP review");
            press(&mut app, "<");
            assert_eq!(doc(&app).pending.as_ref().unwrap().1.frame, 0);
            press(&mut app, ">");
            press(&mut app, "Reject");
            assert_eq!(status(&mut app, id), "rejected");
            assert!(!app.dirty() && !app.editor.can_undo());
            assert_eq!(app.editor.project(), original);
            let id = submit(&mut app);
            assert_eq!(app.editor.project(), original);
            press(&mut app, "Accept");
            assert_eq!(status(&mut app, id), "accepted");
            assert!(app.dirty());
            assert_eq!(app.editor.revision(), 1);
            assert_eq!(app.editor.frame_duration(1), Ok(200));
            assert_eq!(
                app.editor.cel().get(Point::new(2, 0)),
                Some([255, 136, 0, 255])
            );
            press(&mut app, "Edit");
            press(&mut app, "Undo");
            assert_eq!(app.editor.project(), original);
            assert!(!app.editor.can_undo() && app.editor.can_redo());
            press(&mut app, "Stop sharing");
            assert!(app.sharing.session.is_none());
            Server::start_named(&name, || {}).unwrap();
        }
    }

    #[test]
    fn stale_review_never_changes_art_and_replacement_revokes_access() {
        let ctx = egui::Context::default();
        let mut app = PixelForgeApp::new([8, 8]);
        let instance = share(&mut app, &ctx);
        let old_id = doc(&app).id.clone();
        let id = propose(&mut app, &ctx, &instance);
        let stale = edits(doc(&app));
        app.apply(Edit::AddLayer);
        let before = app.editor.project();
        app.decide_mcp(Decision::Accept);
        assert_eq!(app.editor.project(), before);
        assert_eq!(value(doc(&app).status(&id))["status"], "outdated");
        assert!(matches!(
            exchange(&mut app, &ctx, &instance, stale),
            Response::Error(_)
        ));
        let id = propose(&mut app, &ctx, &instance);
        app.editor.select_layer(0).unwrap();
        app.poll_mcp(&ctx);
        assert_eq!(value(doc(&app).status(&id))["status"], "outdated");
        app.history(false);
        propose(&mut app, &ctx, &instance);
        app.replace(Replace::New([4, 4]));
        assert!(app.sharing.session.is_none() && !app.sharing.open);
        Server::start_named(&instance, || {}).unwrap();
        let new = share(&mut app, &ctx);
        assert_ne!(doc(&app).id, old_id);
        assert!(matches!(
            exchange(
                &mut app,
                &ctx,
                &new,
                Request::InspectDocument {
                    document_id: old_id
                }
            ),
            Response::Error(_)
        ));
    }
}
