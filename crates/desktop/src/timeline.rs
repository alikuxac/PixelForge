use crate::{
    Dialog, Document, PixelForgeApp,
    i18n::tr,
    icons::{Icon, action},
    panels::{ACCENT, EDGE, MUTED, PANEL},
};
use eframe::egui::{self, Align2, Button, Color32, FontId, Rect, Sense, StrokeKind, Ui, vec2};
use pixelforge_engine::{
    Edit, Editor, MAX_DURATION_MS, MAX_FRAMES, MAX_LAYER_NAME_CHARS, MAX_TAGS, Tag,
};
use pixelforge_renderer::upload_cel;
use std::time::Duration;

#[derive(Default)]
pub struct Timeline {
    pub onion: bool,
    playback: Option<Playback>,
    loop_tag: Option<usize>,
    duration: Option<u32>,
    pub cel_opacity: Option<u8>,
    last_frame: Option<usize>,
    thumbnails: Vec<Option<(u64, egui::TextureHandle)>>,
}

/// Absolute deadlines avoid drift, even across a long stall or many short frames.
struct Playback {
    start: Option<f64>,
    ends: Vec<(u64, usize)>,
}

impl Playback {
    fn new(editor: &Editor, first: usize, last: usize) -> Self {
        let active = editor.active_frame();
        let current = if (first..=last).contains(&active) {
            active
        } else {
            first
        };
        let mut total = 0;
        let ends = (current..=last)
            .chain(first..current)
            .map(|index| {
                total += u64::from(editor.frame_duration(index).expect("valid frame"));
                (total, index)
            })
            .collect();
        Self { start: None, ends }
    }

    fn at(&mut self, now: f64) -> (usize, Duration) {
        let elapsed = ((now - *self.start.get_or_insert(now)) * 1000.0).round() as u64;
        let phase = elapsed % self.ends.last().expect("at least one frame").0;
        let (end, frame) = self.ends[self.ends.partition_point(|(end, _)| *end <= phase)];
        (frame, Duration::from_millis(end - phase))
    }
}

impl Timeline {
    pub fn playing(&self) -> bool {
        self.playback.is_some()
    }
    pub fn stop(&mut self) {
        self.playback = None;
    }
    pub fn reset_loop(&mut self) {
        self.loop_tag = None;
    }
    pub fn edited(&mut self, edit: &Edit) {
        if matches!(edit, Edit::DeleteFrame | Edit::DeleteTag(_)) {
            self.reset_loop();
        }
    }

    pub fn editing_duration(&self) -> bool {
        self.duration.is_some()
    }

    pub fn cancel_input(&mut self) -> bool {
        let pending = self.duration.is_some() || self.cel_opacity.is_some();
        self.duration = None;
        self.cel_opacity = None;
        pending
    }
}

pub struct TagForm {
    editing: Option<usize>,
    name: String,
    from: usize,
    to: usize,
    error: Option<String>,
}

impl TagForm {
    fn new(editor: &Editor) -> Self {
        Self {
            editing: None,
            name: String::new(),
            from: editor.active_frame() + 1,
            to: editor.frame_count(),
            error: None,
        }
    }
}

impl Document {
    // Toolbar and window actions run before the timeline observes a loss of focus.
    pub fn commit_duration(&mut self) {
        if let Some(ms) = self.timeline.duration.take() {
            self.commit(Edit::SetDuration(ms));
        }
    }

    fn choose_frame(&mut self, index: usize) {
        self.commit_duration();
        self.timeline.cel_opacity = None;
        self.timeline.stop();
        self.gesture = None;
        self.opacity = None;
        if let Err(err) = self.editor.select_frame(index) {
            self.status = err.to_string();
        }
    }

    pub fn step_frame(&mut self, forward: bool) {
        let count = self.editor.frame_count();
        let delta = if forward { 1 } else { count - 1 };
        self.choose_frame((self.editor.active_frame() + delta) % count);
    }

    pub fn toggle_playback(&mut self) {
        if self.timeline.playing() {
            self.timeline.stop();
            return;
        }
        self.commit_duration();
        self.timeline.cel_opacity = None;
        if self.editor.frame_count() <= 1 || self.gesture.is_some() || self.opacity.is_some() {
            return;
        }
        let (first, last) = self
            .timeline
            .loop_tag
            .and_then(|i| self.editor.tags().get(i))
            .map_or((0, self.editor.frame_count() - 1), |tag| (tag.from, tag.to));
        self.timeline.playback = Some(Playback::new(&self.editor, first, last));
    }

    pub fn advance_playback(&mut self, ctx: &egui::Context) {
        if let Some(playback) = &mut self.timeline.playback {
            let (index, delay) = playback.at(ctx.input(|i| i.time));
            self.editor
                .select_frame(index)
                .expect("playback range stays valid until an edit");
            ctx.request_repaint_after(delay);
        }
    }
}

impl PixelForgeApp {
    pub fn timeline_panel(&mut self, ctx: &egui::Context) {
        egui::TopBottomPanel::bottom("timeline")
            .frame(
                egui::Frame::NONE
                    .fill(PANEL)
                    .inner_margin(egui::Margin::symmetric(10, 6)),
            )
            .exact_height(101.)
            .show(ctx, |ui| {
                ui.spacing_mut().item_spacing = vec2(5., 5.);
                let compact = ui.available_width() < 665.;
                let narrow = ui.available_width() < 340.;
                ui.horizontal(|ui| {
                    let playing = self.timeline.playing();
                    if action(
                        ui,
                        if playing { Icon::Pause } else { Icon::Play },
                        if playing {
                            tr("action.pause")
                        } else {
                            tr("action.play")
                        },
                        "Play or pause  ·  Enter",
                        self.editor.frame_count() > 1,
                        playing,
                    )
                    .clicked()
                    {
                        self.toggle_playback();
                        self.advance_playback(ctx);
                    }
                    if ui
                        .add_enabled(
                            self.editor.frame_count() < MAX_FRAMES,
                            Button::new(tr("label.add_frame")),
                        )
                        .on_hover_text("Insert a blank frame  ·  F")
                        .clicked()
                    {
                        self.apply(Edit::AddFrame);
                    }
                    if !compact {
                        self.frame_actions(ui);
                    }
                    let menu = ui.menu_button(if compact { "Edit" } else { "Cel" }, |ui| {
                        self.timeline.stop();
                        if compact {
                            self.frame_actions(ui);
                        }
                        self.cel_opacity(ui);
                    });
                    if menu.inner.is_none() {
                        self.timeline.cel_opacity = None;
                    }
                    let active = self.editor.active_frame();
                    let mut duration = self
                        .timeline
                        .duration
                        .unwrap_or_else(|| self.editor.frame_duration(active).unwrap());
                    let field = ui
                        .push_id(("frame-duration", active), |ui| {
                            ui.add_enabled(
                                !self.timeline.playing(),
                                egui::DragValue::new(&mut duration)
                                    .speed(5.)
                                    .range(1..=MAX_DURATION_MS)
                                    .suffix(" ms"),
                            )
                            .on_hover_text("Frame duration in milliseconds")
                        })
                        .inner;
                    if field.changed() {
                        self.timeline.duration = Some(duration);
                    }
                    if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                        self.timeline.duration = None;
                    } else if !ui.input(|i| i.pointer.primary_down()) && !field.has_focus() {
                        self.commit_duration();
                    }
                    if action(
                        ui,
                        Icon::Onion,
                        if narrow { "" } else { tr("label.onion") },
                        "Tint the previous and next frames behind your drawing",
                        true,
                        self.timeline.onion,
                    )
                    .clicked()
                    {
                        self.timeline.onion = !self.timeline.onion;
                    }
                    if action(
                        ui,
                        Icon::Tag,
                        if narrow { "" } else { tr("label.tags") },
                        "Name frame ranges or choose a playback loop",
                        true,
                        self.timeline.loop_tag.is_some(),
                    )
                    .clicked()
                    {
                        self.dialog = Some(Dialog::Tags(TagForm::new(&self.editor)));
                    }
                    if ui.available_width() > 85. {
                        ui.colored_label(
                            MUTED,
                            format!("{} / {}", active + 1, self.editor.frame_count()),
                        );
                    }
                });
                self.frame_strip(ui);
            });
    }

    fn frame_actions(&mut self, ui: &mut Ui) {
        let index = self.editor.active_frame();
        let count = self.editor.frame_count();
        for (icon, label, tip, enabled, edit) in [
            (
                Icon::Stack,
                "Copy",
                "Duplicate the current frame  ·  Shift+F",
                count < MAX_FRAMES,
                Edit::DuplicateFrame,
            ),
            (
                Icon::Trash,
                "Remove",
                "Delete the current frame",
                count > 1,
                Edit::DeleteFrame,
            ),
            (
                Icon::Left,
                "Earlier",
                "Move frame left",
                index > 0,
                Edit::MoveFrame(index.saturating_sub(1)),
            ),
            (
                Icon::Right,
                "Later",
                "Move frame right",
                index + 1 < count,
                Edit::MoveFrame(index + 1),
            ),
        ] {
            if action(ui, icon, label, tip, enabled, false).clicked() {
                self.apply(edit);
                if ui.layout().main_dir.is_vertical() {
                    ui.close();
                }
            }
        }
    }

    fn cel_opacity(&mut self, ui: &mut Ui) {
        let mut opacity = self
            .timeline
            .cel_opacity
            .unwrap_or_else(|| self.layer().cel_opacity());
        ui.label(tr("label.cel_opacity"));
        let slider = ui.add_enabled(
            !self.layer().locked(),
            egui::Slider::new(&mut opacity, 0..=255).show_value(false),
        );
        ui.monospace(format!("{}%", (u32::from(opacity) * 100 + 127) / 255));
        if ui.input(|i| i.key_pressed(egui::Key::Escape) || !i.focused) {
            self.timeline.cel_opacity = None;
            ui.ctx().stop_dragging();
        } else {
            if slider.changed() {
                self.timeline.cel_opacity = Some(opacity);
            }
            if !ui.input(|i| i.pointer.primary_down())
                && let Some(value) = self.timeline.cel_opacity.take()
            {
                self.apply(Edit::SetCelOpacity(value));
            }
        }
    }

    fn frame_strip(&mut self, ui: &mut Ui) {
        let cur = &mut self.documents[self.active];
        let count = cur.editor.frame_count();
        let active = cur.editor.active_frame();
        let revision = cur.editor.revision();
        cur.timeline.thumbnails.resize_with(count, || None);
        let mut clicked = None;
        egui::ScrollArea::horizontal()
            .id_salt("frames")
            .auto_shrink([false, true])
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    for (index, cached) in cur.timeline.thumbnails.iter_mut().enumerate() {
                        let (rect, response) =
                            ui.allocate_exact_size(vec2(94., 50.), Sense::click());
                        if index == active && cur.timeline.last_frame != Some(active) {
                            response
                                .scroll_to_me_animation(None, egui::style::ScrollAnimation::none());
                        }
                        if !ui.is_rect_visible(rect) {
                            continue;
                        }
                        if response.clicked() {
                            clicked = Some(index);
                        }
                        if cached.as_ref().is_none_or(|(rev, _)| *rev != revision) {
                            let thumbnail = cur.editor.thumbnail(index, 48).expect("valid frame");
                            let texture = upload_cel(ui, cached.take().map(|(_, t)| t), &thumbnail);
                            *cached = Some((revision, texture));
                        }
                        let texture = &cached.as_ref().unwrap().1;
                        let selected = index == active;
                        let fg = if selected { ACCENT } else { Color32::WHITE };
                        response.widget_info(|| {
                            egui::WidgetInfo::selected(
                                egui::WidgetType::Button,
                                true,
                                selected,
                                format!("Frame {}", index + 1),
                            )
                        });
                        let painter = ui.painter();
                        let fill = if selected {
                            ui.visuals().selection.bg_fill
                        } else if response.hovered() {
                            EDGE
                        } else {
                            ui.visuals().extreme_bg_color
                        };
                        painter.rect_filled(rect, 4, fill);
                        if selected {
                            painter.rect_stroke(rect, 4, (1., ACCENT), StrokeKind::Inside);
                        }
                        let size = texture.size_vec2();
                        let preview = Rect::from_center_size(
                            rect.left_center() + vec2(23., 0.),
                            size * (36. / size.max_elem()),
                        );
                        painter.rect_filled(preview, 0, Color32::from_rgb(60, 67, 82));
                        painter.image(
                            texture.id(),
                            preview,
                            Rect::from_min_max(egui::Pos2::ZERO, egui::pos2(1., 1.)),
                            Color32::WHITE,
                        );
                        painter.text(
                            rect.min + vec2(46., 8.),
                            Align2::LEFT_TOP,
                            format!("#{:02}", index + 1),
                            FontId::monospace(12.),
                            fg,
                        );
                        let ms = cur.editor.frame_duration(index).unwrap();
                        let timing = if ms < 10_000 {
                            format!("{ms} ms")
                        } else {
                            format!("{:.1} s", ms as f64 / 1000.)
                        };
                        painter.text(
                            rect.min + vec2(46., 26.),
                            Align2::LEFT_TOP,
                            timing,
                            FontId::proportional(10.5),
                            MUTED,
                        );
                        let mut tip = format!("Frame {} · {ms} ms", index + 1);
                        for (i, tag) in cur
                            .editor
                            .tags()
                            .iter()
                            .enumerate()
                            .filter(|(_, t)| (t.from..=t.to).contains(&index))
                        {
                            let color = if cur.timeline.loop_tag == Some(i) {
                                ACCENT
                            } else {
                                Color32::from_rgb(245, 174, 107)
                            };
                            painter.hline(
                                rect.x_range().shrink(4.),
                                rect.bottom() - 3.,
                                (2., color),
                            );
                            tip.push_str(&format!(
                                "\n{} · {}–{}",
                                tag.name,
                                tag.from + 1,
                                tag.to + 1
                            ));
                        }
                        response.on_hover_text(tip);
                    }
                });
            });
        cur.timeline.last_frame = Some(active);
        if let Some(index) = clicked {
            self.choose_frame(index);
        }
    }

    pub fn tag_dialog(&mut self, ui: &mut Ui, form: &mut TagForm) {
        ui.heading(tr("dialog.tags.heading"));
        if ui
            .selectable_label(self.timeline.loop_tag.is_none(), "Loop all frames")
            .clicked()
        {
            self.timeline.reset_loop();
        }
        let mut remove = None;
        let mut jump = None;
        let loop_tag = self.timeline.loop_tag;
        let tags: Vec<_> = self.editor.tags().iter().collect();
        let mut new_loop_tag: Option<usize> = None;
        egui::ScrollArea::vertical()
            .max_height(160.)
            .show(ui, |ui| {
                for (i, tag) in tags.iter().enumerate() {
                    ui.horizontal(|ui| {
                        let label = format!("{}–{}  {}", tag.from + 1, tag.to + 1, tag.name);
                        if ui
                            .add_sized(
                                [220., 24.],
                                Button::new(label).truncate().selected(loop_tag == Some(i)),
                            )
                            .on_hover_text(format!("Loop {}", tag.name))
                            .clicked()
                        {
                            new_loop_tag = Some(i);
                            jump = Some(tag.from);
                        }
                        if ui.button("Edit").clicked() {
                            *form = TagForm {
                                editing: Some(i),
                                name: tag.name.clone(),
                                from: tag.from + 1,
                                to: tag.to + 1,
                                error: None,
                            };
                        }
                        if ui.button("Delete").clicked() {
                            remove = Some(i);
                        }
                    });
                }
            });
        if let Some(i) = new_loop_tag {
            self.timeline.loop_tag = Some(i);
        }
        if let Some(i) = remove {
            self.apply(Edit::DeleteTag(i));
            *form = TagForm::new(&self.editor);
        }
        if let Some(index) = jump {
            self.choose_frame(index);
            ui.close();
        }
        ui.separator();
        if ui
            .add(
                egui::TextEdit::singleline(&mut form.name)
                    .hint_text("Tag name")
                    .char_limit(MAX_LAYER_NAME_CHARS),
            )
            .changed()
        {
            form.error = None;
        }
        ui.horizontal(|ui| {
            ui.label("From");
            let from =
                ui.add(egui::DragValue::new(&mut form.from).range(1..=self.editor.frame_count()));
            ui.label("To");
            let to = ui.add(
                egui::DragValue::new(&mut form.to).range(form.from..=self.editor.frame_count()),
            );
            if from.changed() || to.changed() {
                form.error = None;
            }
            let title = if form.editing.is_some() {
                "Update"
            } else {
                "Add tag"
            };
            if ui
                .add_enabled(
                    !form.name.trim().is_empty()
                        && (form.editing.is_some() || self.editor.tags().len() < MAX_TAGS),
                    Button::new(title),
                )
                .clicked()
            {
                let tag = Tag {
                    name: form.name.trim().into(),
                    from: form.from - 1,
                    to: form.to - 1,
                };
                let accepted = self.commit(match form.editing {
                    Some(i) => Edit::UpdateTag(i, tag),
                    None => Edit::AddTag(tag),
                });
                if accepted {
                    *form = TagForm::new(&self.editor);
                } else {
                    form.error = Some(self.status.clone());
                }
            }
        });
        if let Some(error) = &form.error {
            ui.colored_label(egui::Color32::LIGHT_RED, error);
        } else if form.editing.is_none() && self.editor.tags().len() == MAX_TAGS {
            ui.small("Tag limit reached. Delete a tag to add another.");
        }
        ui.small("Choose a tag to loop its frames during playback.");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pending_duration_is_committed_before_window_close_or_frame_navigation() {
        let mut app = PixelForgeApp::new([1, 1]);
        app.timeline.duration = Some(280);
        let ctx = egui::Context::default();
        let mut input = egui::RawInput::default();
        input
            .viewports
            .get_mut(&egui::ViewportId::ROOT)
            .unwrap()
            .events
            .push(egui::ViewportEvent::Close);
        let _ = ctx.run(input, |ctx| app.show(ctx));
        assert!(matches!(
            app.dialog,
            Some(Dialog::Confirm(crate::files::Replace::CloseWindow))
        ));
        assert_eq!(app.editor.frame_duration(0), Ok(280));
        app.dialog = None;
        app.apply(Edit::AddFrame);
        app.timeline.duration = Some(390);
        app.step_frame(false);
        assert_eq!(app.editor.frame_duration(1), Ok(390));
        assert_eq!(app.editor.frame_duration(0), Ok(280));
    }

    #[test]
    fn tagged_playback_obeys_each_duration_and_wraps_after_stalls() {
        let mut app = PixelForgeApp::new([1, 1]);
        for duration in [123, 250, 99] {
            app.apply(Edit::AddFrame);
            app.apply(Edit::SetDuration(duration));
        }
        app.apply(Edit::AddTag(Tag {
            name: "Loop".into(),
            from: 1,
            to: 2,
        }));
        app.timeline.loop_tag = Some(0);
        app.toggle_playback();
        let clock = app.timeline.playback.as_mut().unwrap();
        assert_eq!(clock.at(10.), (1, Duration::from_millis(123)));
        assert_eq!(clock.at(10.122), (1, Duration::from_millis(1)));
        assert_eq!(clock.at(10.123), (2, Duration::from_millis(250)));
        assert_eq!(clock.at(10.373), (1, Duration::from_millis(123)));
        assert_eq!(clock.at(383.2), (2, Duration::from_millis(173)));
        app.apply(Edit::DeleteFrame);
        assert!(!app.timeline.playing());
    }
}
