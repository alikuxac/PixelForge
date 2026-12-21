//! Live MCP access is scoped to one explicit opt-in. The UI thread owns the
//! session, captures immutable snapshots and is the only place edits can land.
mod read;
#[cfg(test)]
mod tests;
#[cfg(any(windows, target_os = "macos"))]
mod tray;

use crate::{
    PixelForgeApp,
    panels::ACCENT,
    review::{Decision, Review},
};
use base64::{Engine as _, engine::general_purpose::STANDARD};
use eframe::egui::{self, Frame, RichText, Ui};
use pixelforge_ai::Proposal;
use pixelforge_engine::{EditTarget, Editor};
use pixelforge_formats as formats;
use pixelforge_formats::{ExportConfig, FrameRange, ScaleMode};
use pixelforge_mcp::{Request, Response, pipe::Incoming, pipe::Server};
use serde_json::json;
use std::collections::VecDeque;
use tokio::sync::{mpsc, oneshot};
use uuid::Uuid;

#[derive(Default)]
pub(super) struct Sharing {
    pub open: bool,
    notice: String,
    session: Option<Session>,
    pipe_only: bool,
    /// When enabled, MCP proposals from AI agents are applied immediately
    /// without requiring manual Accept/Reject in the MCP panel.
    auto_accept: bool,
    #[cfg(any(windows, target_os = "macos"))]
    tray: Option<tray::HiddenWindow>,
}

struct Session {
    server: Server,
    document: SharedDocument,
}

struct SharedDocument {
    id: String,
    revision: u64,
    target: EditTarget,
    palette: (usize, usize),
    job: Option<Job>,
    pending: Option<(String, Review)>,
    history: VecDeque<(String, &'static str)>,
}

struct Job {
    revision: u64,
    reply: oneshot::Sender<Response>,
    result: oneshot::Receiver<Result<Prepared, String>>,
}

enum Prepared {
    Preview(Response),
    Proposal(Box<Proposal>),
}

const OUTDATED: &str = "The document changed. Inspect it again before proposing edits.";

impl SharedDocument {
    fn new(app: &PixelForgeApp) -> Self {
        Self {
            id: Uuid::new_v4().to_string(),
            revision: app.editor.revision(),
            target: app.editor.edit_target(),
            palette: app.colors.palette_key(),
            job: None,
            pending: None,
            history: VecDeque::new(),
        }
    }

    // The engine revision covers undo/redo and edits. Our public revision
    // also tracks navigation, selection, the preset and project swatches.
    fn sync(&mut self, editor: &Editor, palette: (usize, usize)) {
        if editor.matches_target(&self.target) && self.palette == palette {
            return;
        }
        self.revision += 1;
        self.target = editor.edit_target();
        self.palette = palette;
        if let Some((id, _)) = self.pending.take() {
            self.record(id, "outdated");
        }
    }

    fn record(&mut self, id: String, status: &'static str) {
        self.history.push_back((id, status));
        if self.history.len() > 128 {
            self.history.pop_front();
        }
    }

    fn status(&self, id: &str) -> Response {
        let status = if self.pending.as_ref().is_some_and(|(key, _)| key == id) {
            "pending"
        } else if let Some((_, status)) = self.history.iter().find(|(key, _)| key == id) {
            status
        } else {
            return Response::Error("Unknown or expired proposal ID.".into());
        };
        Response::Json(json!({"proposal_id":id,"status":status}))
    }

    fn handle(&mut self, app: &PixelForgeApp, ctx: &egui::Context, incoming: Incoming) {
        let Incoming { request, reply } = incoming;
        if reply.is_closed() {
            return;
        }
        let response = match request {
            Request::ListDocuments {} => Response::Json(json!({"documents":[{
                "document_id": self.id, "name":app.files.document_name(), "unsaved":app.dirty()
            }]})),
            Request::ProposalStatus { proposal_id } => self.status(&proposal_id),
            Request::InspectDocument { document_id } if document_id == self.id => self.inspect(app),
            Request::GetSelection {
                document_id,
                offset,
            } if document_id == self.id => self.selection(&app.editor, offset.unwrap_or(0)),
            Request::RenderPreview { document_id, frame } if document_id == self.id => {
                let frame = frame.unwrap_or(app.editor.active_frame());
                let revision = self.revision;
                let snapshot = app.editor.snapshot();
                return self.launch(ctx, reply, move || {
                    read::preview(snapshot, revision, frame).map(Prepared::Preview)
                });
            }
            Request::ExportCustom {
                document_id,
                kind,
                scale_percent,
                custom_width,
                custom_height,
                background,
                frame_from,
                frame_to,
                columns,
                naming,
            } if document_id == self.id => {
                let scale = match (scale_percent, custom_width, custom_height) {
                    (Some(percent), None, None) => ScaleMode::Percent(percent.max(1)),
                    (None, Some(w), Some(h)) => ScaleMode::Custom {
                        width: w.max(1),
                        height: h.max(1),
                    },
                    _ => ScaleMode::default(),
                };
                let bg = background.unwrap_or([0, 0, 0, 0]);
                let frame_range = match (frame_from, frame_to) {
                    (Some(f), Some(t)) => FrameRange::Range { from: f, to: t },
                    _ => FrameRange::All,
                };
                let config = ExportConfig {
                    scale,
                    background: bg,
                    frame_range,
                    naming: naming.unwrap_or_default(),
                };

                let mut buf = Vec::new();
                let result = match kind.as_str() {
                    "png" => {
                        let frame = app.editor.active_frame();
                        formats::export_png_custom(&app.editor, &config, frame, &mut buf)
                    }
                    "gif" => formats::export_gif_custom(&app.editor, &config, &mut buf),
                    "sheet" => {
                        let cols = columns.unwrap_or(1).max(1);
                        formats::export_sheet_custom(&app.editor, &config, cols, &mut buf)
                    }
                    _ => {
                        let _ = reply.send(Response::Error(
                            "Unknown export kind. Use png, gif, or sheet.".into(),
                        ));
                        return;
                    }
                };

                match result {
                    Ok(()) => {
                        let encoded = STANDARD.encode(&buf);
                        let _ = reply.send(Response::Json(json!({
                            "kind": kind,
                            "data_base64": encoded,
                            "byte_len": buf.len(),
                        })));
                    }
                    Err(err) => {
                        let _ = reply.send(Response::Error(format!("{err}")));
                    }
                }
                return;
            }
            Request::ProposeEdits {
                document_id,
                revision,
                summary,
                commands,
            } if document_id == self.id => {
                if revision != self.revision {
                    Response::Error(OUTDATED.into())
                } else if self.pending.is_some() {
                    Response::Error("The artist is already reviewing an MCP proposal.".into())
                } else {
                    let snapshot = app.editor.snapshot();
                    return self.launch(ctx, reply, move || {
                        let text = json!({"summary":summary,"commands":commands}).to_string();
                        Proposal::prepare(snapshot, &text)
                            .map(|p| Prepared::Proposal(Box::new(p)))
                            .map_err(|err| err.to_string())
                    });
                }
            }
            _ => Response::Error("Document is not shared. Call list_documents again.".into()),
        };
        let _ = reply.send(response);
    }

    // Keep PNG encoding and the potentially large raster batch off the UI thread.
    // At most one snapshot is being processed in addition to the review on screen.
    fn launch(
        &mut self,
        ctx: &egui::Context,
        reply: oneshot::Sender<Response>,
        work: impl FnOnce() -> Result<Prepared, String> + Send + 'static,
    ) {
        if self.job.is_some() {
            let _ = reply.send(Response::Error(
                "PixelForge is generating a preview. Retry shortly.".into(),
            ));
            return;
        }
        let repaint = ctx.clone();
        let (sender, result) = oneshot::channel();
        if let Err(err) = std::thread::Builder::new()
            .name("mcp-preview".into())
            .spawn(move || {
                let _ = sender.send(work());
                repaint.request_repaint();
            })
        {
            let _ = reply.send(Response::Error(format!("{err}")));
            return;
        }
        self.job = Some(Job {
            revision: self.revision,
            reply,
            result,
        });
    }

    fn finish_job(&mut self) {
        let Some(job) = &mut self.job else {
            return;
        };
        let result = match job.result.try_recv() {
            Err(oneshot::error::TryRecvError::Empty) => return,
            Err(oneshot::error::TryRecvError::Closed) => Err("Preview worker stopped.".into()),
            Ok(result) => result,
        };
        let job = self.job.take().unwrap();
        let response = match result {
            Err(err) => Response::Error(err),
            Ok(Prepared::Preview(response)) => response,
            Ok(Prepared::Proposal(_)) if job.revision != self.revision => {
                Response::Error(OUTDATED.into())
            }
            Ok(Prepared::Proposal(proposal)) => {
                let id = Uuid::new_v4().to_string();
                let response = Response::Json(json!({"proposal_id":id, "status":"pending"}));
                if job.reply.send(response).is_ok() {
                    self.pending = Some((id, Review::new(*proposal)));
                }
                return;
            }
        };
        let _ = job.reply.send(response);
    }
}

impl Sharing {
    pub fn button(&mut self, ui: &mut Ui) -> bool {
        let label = match &self.session {
            None => RichText::new("MCP"),
            Some(s) if s.document.pending.is_some() => {
                RichText::new("MCP review").strong().color(ACCENT)
            }
            Some(_) => RichText::new("MCP on").color(ACCENT),
        };
        ui.toggle_value(&mut self.open, label)
            .on_hover_text("Share this document with local MCP clients or review proposed edits")
            .clicked()
    }

    pub(super) fn close_session(&mut self) {
        self.session = None;
        self.open = false;
    }
}

impl PixelForgeApp {
    // Hidden windows still process incoming requests, preview completions and
    // recovery deadlines. Skip the canvas, timeline, and all keyboard shortcuts.
    pub(super) fn background_frame(&mut self, ctx: &egui::Context) -> bool {
        #[cfg(any(windows, target_os = "macos"))]
        if let Some(tray) = &self.sharing.tray {
            if !tray.restore_requested() && !ctx.input(|i| i.viewport().close_requested()) {
                self.poll_mcp(ctx);
                #[cfg(feature = "builtin-ai")]
                self.assistant.poll(&self.editor);
                self.poll_recovery(ctx, std::time::Instant::now());
                if self.sharing.session.is_some() && self.dialog.is_none() {
                    return true;
                }
            }
            self.sharing.tray = None;
            #[cfg(windows)]
            crate::windows_loop::hidden(false);
            ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
            ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
            ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
            ctx.request_repaint();
        }
        false
    }

    #[cfg(any(windows, target_os = "macos"))]
    fn hide_window(&mut self, ctx: &egui::Context) {
        match tray::HiddenWindow::new(ctx) {
            Ok(tray) => {
                self.commit_duration();
                self.timeline.stop();
                self.sharing.tray = Some(tray);
                #[cfg(windows)]
                crate::windows_loop::hidden(true);
                self.sharing.notice.clear();
                ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(true));
                ctx.request_repaint();
            }
            Err(err) => self.sharing.notice = format!("Could not create the restore icon. {err}"),
        }
    }

    pub(super) fn poll_mcp(&mut self, ctx: &egui::Context) {
        let Some(mut session) = self.sharing.session.take() else {
            return;
        };

        // Sync and finish any pending job, then check auto-accept.
        let should_auto = {
            let doc = &mut session.document;
            doc.sync(&self.editor, self.colors.palette_key());
            doc.finish_job();
            self.sharing.auto_accept && doc.pending.is_some()
        };

        if should_auto {
            self.sharing.session = Some(session);
            self.decide_mcp(Decision::Accept);
            let Some(mut session) = self.sharing.session.take() else {
                return;
            };
            let doc = &mut session.document;
            doc.sync(&self.editor, self.colors.palette_key());
            Self::recv_requests(self, ctx, &mut session);
            self.sharing.session = Some(session);
            return;
        }

        // Normal path: handle incoming requests.
        let doc = &mut session.document;
        // sync and finish_job were already done above.
        for _ in 0..4 {
            match session.server.try_recv() {
                Ok(incoming) => {
                    doc.handle(self, ctx, incoming);
                }
                Err(mpsc::error::TryRecvError::Empty) => break,
                Err(mpsc::error::TryRecvError::Disconnected) => {
                    self.sharing.notice =
                        "The MCP listener stopped. Share again to reconnect.".into();
                    return;
                }
            }
            ctx.request_repaint();
        }
        self.sharing.session = Some(session);
    }

    fn recv_requests(&mut self, ctx: &egui::Context, session: &mut Session) {
        let doc = &mut session.document;
        for _ in 0..4 {
            match session.server.try_recv() {
                Ok(incoming) => {
                    doc.handle(self, ctx, incoming);
                }
                Err(mpsc::error::TryRecvError::Empty) => break,
                Err(mpsc::error::TryRecvError::Disconnected) => {
                    self.sharing.notice =
                        "The MCP listener stopped. Share again to reconnect.".into();
                    return;
                }
            }
            ctx.request_repaint();
        }
    }
    pub(super) fn mcp_panel(&mut self, ctx: &egui::Context, bar: Frame) {
        let width = if ctx.content_rect().width() < 980. {
            246.
        } else {
            308.
        };
        let mut decision = Decision::None;
        #[cfg(any(windows, target_os = "macos"))]
        let mut hide = false;
        egui::SidePanel::right("mcp")
            .resizable(false).exact_width(width).frame(bar).show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.strong(crate::i18n::tr("mcp.title"));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.button("Layers").clicked() { self.sharing.open = false; }
                });
            });
            ui.separator();
            if self.sharing.session.is_none() {
                ui.label("Share this document with local MCP clients, including unsaved changes, layer names, the palette and selected pixels.");
                ui.add_space(6.);
                ui.strong("Clients may forward artwork to their own model providers.");
                ui.add_space(6.);
                ui.label("You review each proposal here before any edits are applied. Sharing ends when you stop it or close this document.");
                ui.separator();
                ui.checkbox(&mut self.sharing.pipe_only, "Stdio bridge only");
                if !self.sharing.pipe_only {
                    ui.small("Also start a local HTTP server on a free port. Each session gets a new access token.");
                }
                if ui.button(crate::i18n::tr("mcp.share")).clicked() {
                    let repaint = ctx.clone();
                    let wake = move || repaint.request_repaint();
                    let result = if self.sharing.pipe_only { Server::start(wake) } else { Server::start_with_http(wake) };
                    match result {
                        Ok(server) => {
                            self.sharing.session = Some(Session { server, document: SharedDocument::new(self) });
                            self.sharing.notice.clear();
                        }
                        Err(e) => self.sharing.notice = format!("Could not start MCP sharing. {e}"),
                    }
                }
                ui.colored_label(ui.visuals().error_fg_color, &self.sharing.notice);
                return;
            }
            let mut session = self.sharing.session.take().unwrap();
            let stop = ui.horizontal(|ui| {
                let stop = ui.button(crate::i18n::tr("mcp.stop")).clicked();
                #[cfg(any(windows, target_os = "macos"))]
                {
                    hide = ui.button("Hide window")
                        .on_hover_text("Keep sharing and pause playback. Click the PixelForge tray or menu bar icon to return.")
                        .clicked();
                }
                stop
            }).inner;
            if stop {
                self.sharing.session = None;
                self.sharing.notice.clear();
                return;
            }
            ui.separator();
            ui.checkbox(&mut self.sharing.auto_accept, "Auto-accept proposals")
                .on_hover_text("When enabled, MCP proposals from AI agents are applied immediately without manual Accept/Reject.");
            let doc = &mut session.document;
            let editor = &self.editor;
            let palette_key = self.colors.palette_key();
            doc.sync(editor, palette_key);
            if let Some((id, review)) = &mut doc.pending {
                ui.strong(format!("External proposal · {}", &id[..8]));
                ui.push_id(id.as_str(), |ui| decision = review.ui(ui));
            } else {
                ui.colored_label(ACCENT, "Sharing this document");
                if let Some(endpoint) = session.server.http_endpoint() {
                    ui.label("Streamable HTTP");
                    ui.add(egui::Label::new(RichText::new(&endpoint.url).monospace().small()).wrap().selectable(true));
                    ui.horizontal(|ui| {
                        if ui.button("Copy URL").clicked() {
                            ctx.copy_text(endpoint.url.clone());
                            self.sharing.notice = "URL copied.".into();
                        }
                        if ui.button("Copy token").on_hover_text("Copy the secret bearer token to the system clipboard").clicked() {
                            ctx.copy_text(endpoint.token.clone());
                            self.sharing.notice = "Session token copied. Keep it private.".into();
                        }
                    });
                    ui.small("Use the URL and bearer token in a trusted MCP client. Both expire when sharing stops.");
                } else {
                    ui.small("Stdio bridge only. No HTTP port is open.");
                }
                ui.separator();
                ui.label("External edits appear here for review.");
                #[cfg(any(windows, target_os = "macos"))]
                ui.small(if cfg!(windows) { "While hidden, click the PixelForge icon in the system tray to return." } else { "While hidden, click the PixelForge icon in the menu bar to return." });
                if let Some((id,status)) = doc.history.back() {
                    ui.small(format!("Last proposal · {} · {status}", &id[..8]));
                }
            }
            if !self.sharing.notice.is_empty() {
                ui.small(&self.sharing.notice);
            }
            self.sharing.session = Some(session);
        });
        #[cfg(any(windows, target_os = "macos"))]
        if hide && self.sharing.session.is_some() {
            self.hide_window(ctx);
        }
        if !matches!(decision, Decision::None) {
            self.decide_mcp(decision);
        }
    }

    fn decide_mcp(&mut self, decision: Decision) {
        if matches!(decision, Decision::Accept) {
            self.commit_duration();
        }
        let Some(mut session) = self.sharing.session.take() else {
            return;
        };
        let doc = &mut session.document;
        doc.sync(&self.editor, self.colors.palette_key());
        if let Some((id, review)) = doc.pending.take() {
            let status = match decision {
                Decision::Accept => match self.apply_proposal(review.proposal.batch, "MCP") {
                    Ok(()) => "accepted",
                    Err(err) => {
                        self.status = err;
                        "outdated"
                    }
                },
                Decision::Reject => "rejected",
                Decision::None => unreachable!(),
            };
            doc.record(id, status);
        }
        self.sharing.session = Some(session);
    }
}
