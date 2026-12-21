use crate::{
    PixelForgeApp, TOOLS,
    colors::PaletteAction,
    files::{Dialog, EffectChoice},
    help::shortcut,
    i18n::tr,
    icons::{Icon, action},
};
use eframe::egui::{
    self, Align, Align2, Button, Color32, FontId, Frame, Layout, Margin, Rect, RichText, Sense,
    Stroke, Ui, vec2,
};
use pixelforge_engine::{BlendMode, Edit, MAX_LAYER_NAME_CHARS, Point, Selection, Transform};

pub(super) const ACCENT: Color32 = Color32::from_rgb(255, 189, 104);
pub(super) const MINT: Color32 = Color32::from_rgb(98, 220, 194);
pub(super) const PANEL: Color32 = Color32::from_rgb(32, 38, 51);
pub(super) const MUTED: Color32 = Color32::from_rgb(168, 181, 205);
pub(super) const EDGE: Color32 = Color32::from_rgb(63, 74, 95);

pub fn theme(ctx: &egui::Context) {
    // Keep the canvas chrome and widgets consistent when the OS switches themes.
    ctx.set_theme(egui::Theme::Dark);
    let mut visuals = egui::Visuals::dark();
    visuals.panel_fill = PANEL;
    visuals.window_fill = PANEL;
    visuals.extreme_bg_color = Color32::from_rgb(19, 24, 35);
    visuals.selection.bg_fill = Color32::from_rgb(83, 62, 43);
    visuals.selection.stroke = Stroke::new(1.0, ACCENT);
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0, EDGE);
    visuals.widgets.noninteractive.fg_stroke.color = Color32::from_rgb(211, 216, 228);
    visuals.widgets.inactive.weak_bg_fill = Color32::from_rgb(48, 57, 75);
    visuals.widgets.inactive.fg_stroke.color = Color32::from_rgb(223, 228, 238);
    visuals.widgets.hovered.weak_bg_fill = Color32::from_rgb(67, 80, 103);
    visuals.widgets.active.weak_bg_fill = Color32::from_rgb(85, 70, 55);
    visuals.widgets.active.bg_stroke = Stroke::new(1., ACCENT);
    visuals.widgets.hovered.bg_stroke = Stroke::new(1., MUTED);
    visuals.widgets.inactive.bg_fill = Color32::from_rgb(55, 66, 84);
    visuals.widgets.inactive.corner_radius = 4.into();
    visuals.widgets.hovered.expansion = 0.;
    visuals.widgets.active.expansion = 0.;
    visuals.hyperlink_color = MINT;
    visuals.interact_cursor = Some(egui::CursorIcon::PointingHand);
    ctx.set_visuals(visuals);
    ctx.style_mut(|s| {
        s.text_styles
            .insert(egui::TextStyle::Small, FontId::proportional(11.5));
        s.spacing.item_spacing = vec2(5.0, 5.0);
        s.spacing.window_margin = Margin::same(14);
        s.spacing.button_padding = vec2(7.0, 4.0);
        s.spacing.interact_size.y = 23.0;
    });
}

fn heading(ui: &mut Ui, text: &str) {
    ui.label(
        RichText::new(text)
            .size(11.5)
            .color(MUTED)
            .strong()
            .extra_letter_spacing(1.3),
    );
}

const CHROME: Color32 = Color32::from_rgb(25, 30, 42);

impl PixelForgeApp {
    fn menu_bar(&mut self, ui: &mut Ui) {
        ui.scope(|ui| {
            // Five menus (File, Edit, View, Help, Language) need a little more
            // room than four did; the toolbar buttons follow after this scope.
            ui.set_max_width(240.);
            egui::MenuBar::new().ui(ui, |ui| {
                self.file_menu(ui);
                ui.menu_button(tr("menu.edit"), |ui| {
                    for (name, key, redo, enabled) in [
                        (tr("menu.undo"), "Ctrl+Z", false, self.editor.can_undo()),
                        (
                            tr("menu.redo"),
                            "Ctrl+Shift+Z",
                            true,
                            self.editor.can_redo(),
                        ),
                    ] {
                        if ui
                            .add_enabled(enabled, Button::new(name).shortcut_text(shortcut(key)))
                            .clicked()
                        {
                            self.history(redo);
                            ui.close();
                        }
                    }
                    ui.separator();
                    let has_selection = self.editor.selection().is_some();
                    for (name, key, action) in [
                        (tr("menu.cut"), "Ctrl+X", 0),
                        (tr("menu.copy"), "Ctrl+C", 1),
                        (tr("menu.paste"), "Ctrl+V", 2),
                    ] {
                        let enabled = match action {
                            0 | 1 => has_selection,
                            _ => self.clipboard.is_some(),
                        };
                        if ui
                            .add_enabled(enabled, Button::new(name).shortcut_text(shortcut(key)))
                            .clicked()
                        {
                            match action {
                                0 => self.cut(),
                                1 => self.copy(),
                                _ => self.paste(),
                            }
                            ui.close();
                        }
                    }
                    ui.separator();
                    if ui
                        .add(Button::new(tr("menu.select_all")).shortcut_text(shortcut("Ctrl+A")))
                        .clicked()
                    {
                        self.select_all();
                        ui.close();
                    }
                    if ui
                        .add_enabled(
                            self.editor.selection().is_some(),
                            Button::new(tr("menu.deselect")).shortcut_text(shortcut("Ctrl+D")),
                        )
                        .clicked()
                    {
                        self.select(None);
                        ui.close();
                    }
                    ui.separator();
                    if ui.button(tr("menu.outline")).clicked() {
                        ui.close();
                        self.dialog = Some(Dialog::Outline([0.0, 0.0, 0.0, 1.0]));
                    }
                    if ui.button(tr("menu.replace_color")).clicked() {
                        ui.close();
                        self.dialog = Some(Dialog::ReplaceColor {
                            from: [0.0, 0.0, 0.0, 1.0],
                            to: [1.0, 1.0, 1.0, 1.0],
                        });
                    }
                    ui.separator();
                    if ui.button(tr("menu.effects")).clicked() {
                        ui.close();
                        self.dialog = Some(Dialog::Effects(EffectChoice::default()));
                    }
                    ui.separator();
                    if ui.button(tr("menu.resize_canvas")).clicked() {
                        ui.close();
                        let [width, height] = self.size;
                        self.dialog = Some(Dialog::ResizeCanvas {
                            width,
                            height,
                            anchor: 1,
                        });
                    }
                    if ui.button(tr("menu.scale_canvas")).clicked() {
                        ui.close();
                        self.dialog = Some(Dialog::ScaleCanvas { factor: 2 });
                    }
                });
                ui.menu_button(tr("menu.view"), |ui| {
                    if ui
                        .add(egui::Button::new(tr("menu.fit_canvas")).shortcut_text("Home"))
                        .clicked()
                    {
                        self.view.fit = true;
                        ui.close();
                    }
                    ui.checkbox(&mut self.view.grid, tr("view.pixel_grid"));
                    ui.checkbox(&mut self.view.tile, tr("view.tile"));
                    ui.checkbox(&mut self.mirror[0], tr("view.mirror_x"));
                    ui.checkbox(&mut self.mirror[1], tr("view.mirror_y"));
                    ui.separator();
                    if ui.button(tr("view.add_guide_x")).clicked() {
                        let x = self.size[0] as i32 / 2;
                        if !self.view.guides_x.contains(&x) {
                            self.view.guides_x.push(x);
                        }
                        ui.close();
                    }
                    if ui.button(tr("view.add_guide_y")).clicked() {
                        let y = self.size[1] as i32 / 2;
                        if !self.view.guides_y.contains(&y) {
                            self.view.guides_y.push(y);
                        }
                        ui.close();
                    }
                    if ui
                        .add_enabled(
                            !self.view.guides_x.is_empty() || !self.view.guides_y.is_empty(),
                            Button::new(tr("view.clear_guides")),
                        )
                        .clicked()
                    {
                        self.view.guides_x.clear();
                        self.view.guides_y.clear();
                        ui.close();
                    }
                    ui.separator();
                    ui.checkbox(&mut self.show_tools, tr("view.tools"));
                    ui.checkbox(&mut self.show_colors, tr("view.colors"));
                    ui.checkbox(&mut self.show_layers, tr("view.layers"));
                    ui.checkbox(&mut self.show_frames, tr("view.frames_timeline"));
                    ui.separator();
                    if ui
                        .add(
                            egui::Button::new(if self.hide_panels {
                                tr("view.show_panels")
                            } else {
                                tr("view.hide_panels")
                            })
                            .shortcut_text("F4"),
                        )
                        .clicked()
                    {
                        self.hide_panels = !self.hide_panels;
                        ui.close();
                    }
                });
                self.help_menu(ui);
                self.language_menu(ui);
            });
        });
        ui.separator();
        if action(
            ui,
            Icon::Save,
            "Save",
            &shortcut("Save project  ·  Ctrl+S"),
            true,
            false,
        )
        .clicked()
        {
            self.save(false);
        }
        if action(
            ui,
            Icon::Undo,
            "Undo",
            &shortcut("Undo  ·  Ctrl+Z"),
            self.editor.can_undo(),
            false,
        )
        .clicked()
        {
            self.history(false);
        }
        if action(
            ui,
            Icon::Redo,
            "Redo",
            &shortcut("Redo  ·  Ctrl+Shift+Z"),
            self.editor.can_redo(),
            false,
        )
        .clicked()
        {
            self.history(true);
        }
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            #[cfg(feature = "builtin-ai")]
            self.assistant_button(ui);
            #[cfg(not(feature = "builtin-ai"))]
            action(
                ui,
                Icon::Spark,
                "AI · Coming soon",
                "Built-in AI is coming soon. Use MCP to connect an external assistant.",
                false,
                false,
            );
            if self.sharing.button(ui) {
                #[cfg(feature = "builtin-ai")]
                {
                    self.assistant.open = false;
                }
                self.hide_panels = false;
            }
            if ui.available_width() > 110. {
                ui.separator();
                let name = self.files.document_name();
                ui.add_sized(
                    [ui.available_width().min(280.), 24.],
                    egui::Label::new(RichText::new(&name).color(MUTED)).truncate(),
                )
                .on_hover_text(name);
            }
        });
    }

    fn canvas_bar(&mut self, ui: &mut Ui) {
        let wide = ui.available_width() > 500.;
        ui.spacing_mut().item_spacing.x = 4.;
        if action(
            ui,
            Icon::Grid,
            if wide { tr("label.grid") } else { "" },
            "Toggle pixel grid  ·  G",
            true,
            self.view.grid,
        )
        .clicked()
        {
            self.view.grid = !self.view.grid;
        }
        if action(
            ui,
            Icon::Tile,
            if wide { tr("view.tile") } else { "" },
            "Tile the canvas and wrap strokes across edges  ·  T",
            true,
            self.view.tile,
        )
        .clicked()
        {
            self.view.tile = !self.view.tile;
        }
        for (i, icon, label, tip) in [
            (
                0,
                Icon::MirrorX,
                tr("view.mirror_x"),
                "Reflect left and right",
            ),
            (
                1,
                Icon::MirrorY,
                tr("view.mirror_y"),
                "Reflect top and bottom",
            ),
        ] {
            if action(
                ui,
                icon,
                if wide { label } else { "" },
                tip,
                true,
                self.mirror[i],
            )
            .clicked()
            {
                self.mirror[i] = !self.mirror[i];
            }
        }
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if action(
                ui,
                Icon::Fit,
                tr("label.fit"),
                "Center and fit  ·  Home",
                true,
                false,
            )
            .clicked()
            {
                self.view.fit = true;
            }
            if action(
                ui,
                Icon::ZoomIn,
                "",
                "Zoom in  ·  +",
                self.view.zoom < pixelforge_renderer::MAX_ZOOM,
                false,
            )
            .clicked()
            {
                self.view.step(1);
            }
            ui.monospace(format!("{:2}×", self.view.zoom));
            if action(
                ui,
                Icon::ZoomOut,
                "",
                "Zoom out  ·  −",
                self.view.zoom > 1,
                false,
            )
            .clicked()
            {
                self.view.step(-1);
            }
        });
    }

    pub fn panels(&mut self, ctx: &egui::Context) {
        let bar = Frame::NONE
            .fill(PANEL)
            .inner_margin(Margin::symmetric(10, 8));
        egui::TopBottomPanel::top("toolbar")
            .frame(bar.fill(CHROME).inner_margin(Margin::symmetric(10, 5)))
            .show(ctx, |ui| {
                ui.horizontal(|ui| self.menu_bar(ui));
            });
        egui::TopBottomPanel::bottom("status")
            .frame(bar.fill(CHROME).inner_margin(Margin::symmetric(12, 5)))
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.monospace(format!("{} × {} px", self.size[0], self.size[1]));
                    ui.separator();
                    ui.monospace(
                        self.view
                            .hover
                            .map(|p| format!("{:3}, {:3}", p.x, p.y))
                            .unwrap_or_else(|| "  —,   —".into()),
                    );
                    ui.separator();
                    ui.colored_label(ACCENT, format!("L  {}", self.tools[0].name()));
                    ui.colored_label(MINT, format!("R  {}", self.tools[1].name()));
                    ui.separator();
                    ui.add_sized(
                        [(ui.available_width() - 96.).max(0.), 20.],
                        egui::Label::new(&self.status).truncate(),
                    )
                    .on_hover_text(&self.status);
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if self.dirty() {
                            ui.colored_label(ACCENT, tr("status.unsaved"))
                                .on_hover_text(shortcut("Save project  ·  Ctrl+S"));
                        } else if self.files.has_path() {
                            ui.colored_label(MINT, tr("status.saved"));
                        } else {
                            ui.colored_label(MUTED, tr("status.untitled"));
                        }
                    });
                });
            });
        if !self.hide_panels {
            if self.show_tools {
                egui::SidePanel::left("tools")
                    .resizable(false)
                    .exact_width(174.)
                    .frame(bar)
                    .show(ctx, |ui| {
                        let compact = ui.available_height() < 630.;
                        if compact {
                            ui.spacing_mut().item_spacing.y = 2.;
                            ui.spacing_mut().interact_size.y = 20.;
                            ui.spacing_mut().button_padding.y = 2.;
                        }
                        // The tool list scrolls on its own so a long list can
                        // never push the selection controls out of view.
                        let tools_height = (ui.available_height() - 208.).max(120.);
                        egui::ScrollArea::vertical()
                            .id_salt("tool-list")
                            .max_height(tools_height)
                            .show(ui, |ui| self.tool_panel(ui, compact));
                        ui.separator();
                        egui::ScrollArea::vertical()
                            .id_salt("selection-list")
                            .show(ui, |ui| self.selection_panel(ui));
                    });
            }
            if self.inspector_visible() {
                self.inspector_panel(ctx, bar);
            }
            if self.show_frames {
                self.timeline_panel(ctx);
            }
        }
        egui::TopBottomPanel::top("canvas-tools")
            .frame(bar.inner_margin(Margin::symmetric(10, 5)))
            .show(ctx, |ui| {
                ui.horizontal(|ui| self.canvas_bar(ui));
            });
    }

    fn inspector_visible(&self) -> bool {
        if self.sharing.open {
            return true;
        }
        #[cfg(feature = "builtin-ai")]
        if self.assistant.open {
            return true;
        }
        self.show_colors || self.show_layers
    }

    fn inspector_panel(&mut self, ctx: &egui::Context, bar: Frame) {
        if self.sharing.open {
            return self.mcp_panel(ctx, bar);
        }
        #[cfg(feature = "builtin-ai")]
        if self.assistant.open {
            return self.assistant_panel(ctx, bar);
        }
        egui::SidePanel::right("inspector")
            .resizable(false)
            .exact_width(252.)
            .frame(bar)
            .show(ctx, |ui| {
                if ui.available_height() < 620. {
                    ui.spacing_mut().item_spacing.y = 3.;
                    ui.spacing_mut().button_padding.y = 2.;
                    ui.spacing_mut().interact_size.y = 21.;
                }
                if self.show_colors {
                    heading(ui, tr("panel.colors"));
                    match self.colors.ui(ui) {
                        PaletteAction::None => {}
                        PaletteAction::Import => self.import_palette(),
                        PaletteAction::Export => self.export_palette(),
                    }
                }
                if self.show_colors && self.show_layers {
                    ui.separator();
                }
                if self.show_layers {
                    self.layers_panel(ui);
                }
            });
    }

    fn tool_panel(&mut self, ui: &mut Ui, compact: bool) {
        heading(ui, tr("panel.tools"));
        let row_height = if compact { 21. } else { 32. };
        for (tool, name, key) in TOOLS {
            let left = self.tools[0] == tool;
            let right = self.tools[1] == tool;
            let (r, response) =
                ui.allocate_exact_size(vec2(ui.available_width(), row_height), Sense::click());
            let painter = ui.painter();
            let fg = if left {
                ACCENT
            } else if right {
                MINT
            } else {
                ui.visuals().text_color()
            };
            if left || right || response.hovered() || response.has_focus() {
                let fill = if response.hovered() {
                    ui.visuals().widgets.hovered.weak_bg_fill
                } else if left {
                    ui.visuals().selection.bg_fill
                } else {
                    Color32::from_rgb(34, 69, 72)
                };
                painter.rect_filled(r, 4, fill);
                if left || right {
                    painter.rect_filled(
                        Rect::from_min_size(r.min + vec2(0., 2.), vec2(3., row_height - 4.)),
                        1,
                        fg,
                    );
                }
                if response.has_focus() {
                    painter.rect_stroke(r, 4, (1., Color32::WHITE), egui::StrokeKind::Inside);
                }
            }
            let key = key.name();
            Icon::Tool(tool).paint(
                ui,
                r.left_center() + vec2(18., 0.),
                if compact { 17. } else { 21. },
                fg,
                if left || right { fg } else { MINT },
            );
            painter.text(
                r.left_center() + vec2(35., 0.),
                Align2::LEFT_CENTER,
                name,
                FontId::proportional(13.5),
                fg,
            );
            let badge = match (left, right) {
                (true, true) => "LR",
                (true, false) => "L",
                (false, true) => "R",
                _ => "",
            };
            painter.text(
                r.right_center() - vec2(31., 0.),
                Align2::RIGHT_CENTER,
                badge,
                FontId::monospace(12.),
                fg,
            );
            painter.text(
                r.right_center() - vec2(12., 0.),
                Align2::CENTER_CENTER,
                key,
                FontId::monospace(11.5),
                MUTED,
            );
            if response.clicked() {
                self.tools[0] = tool;
                self.crop = None;
            }
            if response.secondary_clicked() {
                self.tools[1] = tool;
                self.crop = None;
            }
            response.widget_info(|| {
                egui::WidgetInfo::selected(
                    egui::WidgetType::Button,
                    true,
                    left || right,
                    format!("{name} {badge}"),
                )
            });
            response
                .on_hover_cursor(egui::CursorIcon::PointingHand)
                .on_hover_text(format!("{name}  ·  {key} for left, Shift+{key} for right"));
        }
        if !compact || self.editor.selection().is_none() {
            ui.small("Left or right click to assign");
        }
        ui.checkbox(&mut self.filled, tr("label.filled_shapes"));
        ui.checkbox(&mut self.dither, tr("label.dither"));
        ui.horizontal(|ui| {
            ui.label(tr("label.brush_size"));
            ui.add(egui::DragValue::new(&mut self.brush_size).range(1..=64));
        });
        ui.horizontal(|ui| {
            ui.label(tr("label.tolerance"));
            ui.add(egui::DragValue::new(&mut self.tolerance).range(0..=255));
        });
    }

    fn selection_panel(&mut self, ui: &mut Ui) {
        if let Some(reference) = self.view.reference.as_mut() {
            heading(ui, tr("panel.reference"));
            ui.small(&reference.name);
            ui.checkbox(&mut reference.visible, tr("reference.visible"));
            ui.horizontal(|ui| {
                ui.label(tr("reference.opacity"));
                ui.add(egui::Slider::new(&mut reference.opacity, 0.0..=1.0).show_value(false));
            });
            if ui.button(tr("reference.remove")).clicked() {
                self.view.reference = None;
                self.status = "Reference image removed".into();
            }
            ui.separator();
        }
        if let Some(region) = self.crop {
            heading(ui, tr("panel.crop"));
            ui.monospace(format!(
                "{}×{} at {}, {}",
                region.width, region.height, region.origin.x, region.origin.y
            ));
            ui.horizontal(|ui| {
                if ui
                    .button(tr("action.apply_crop"))
                    .on_hover_text(shortcut("Apply crop  ·  Enter"))
                    .clicked()
                {
                    self.apply_crop();
                }
                if ui
                    .button(tr("action.cancel"))
                    .on_hover_text(shortcut("Cancel crop  ·  Esc"))
                    .clicked()
                {
                    self.crop = None;
                    self.status = "Crop cancelled".into();
                }
            });
            ui.separator();
        }
        heading(ui, tr("panel.selection"));
        ui.horizontal(|ui| {
            if ui
                .button(tr("label.select_all"))
                .on_hover_text(shortcut("Ctrl+A"))
                .clicked()
            {
                self.select_all();
            }
            if ui
                .add_enabled(
                    self.editor.selection().is_some(),
                    Button::new(tr("menu.deselect")),
                )
                .on_hover_text(shortcut("Ctrl+D"))
                .clicked()
            {
                self.select(None);
            }
        });
        ui.horizontal(|ui| {
            if ui
                .add_enabled(
                    self.editor.selection().is_some(),
                    Button::new(tr("menu.invert_selection")),
                )
                .clicked()
            {
                self.invert_selection();
            }
        });
        ui.horizontal(|ui| {
            for (mode, label) in [
                (pixelforge_engine::Combine::Replace, "■"),
                (pixelforge_engine::Combine::Add, "+"),
                (pixelforge_engine::Combine::Subtract, "−"),
                (pixelforge_engine::Combine::Intersect, "∩"),
            ] {
                if ui
                    .selectable_label(self.combine == mode, label)
                    .on_hover_text(match mode {
                        pixelforge_engine::Combine::Replace => {
                            "New selections replace the current one"
                        }
                        pixelforge_engine::Combine::Add => "Add the new area to the selection",
                        pixelforge_engine::Combine::Subtract => {
                            "Remove the new area from the selection"
                        }
                        pixelforge_engine::Combine::Intersect => "Keep only the overlap",
                    })
                    .clicked()
                {
                    self.combine = mode;
                }
            }
        });
        let cel = self.editor.cel();
        let origin = cel.offset();
        if (origin != Point::default() || [cel.width(), cel.height()] != self.size)
            && ui.button(tr("label.select_cel"))
                .on_hover_text("Select the whole layer, including off-canvas pixels. Use arrow keys to move it back.")
                .clicked()
        {
            let end = Point::new(
                origin.x + (cel.width() - 1) as i32,
                origin.y + (cel.height() - 1) as i32,
            );
            self.select(Some(Selection::rectangle(origin, end).expect("cel bounds")));
        }
        let Some(mask) = self.editor.selection() else {
            ui.small("Use Select or Wand, then Move to drag pixels.");
            return;
        };
        let origin = mask.origin();
        ui.monospace(format!(
            "{}×{} at {}, {}",
            mask.width(),
            mask.height(),
            origin.x,
            origin.y
        ));
        ui.add_enabled_ui(self.layer().visible() && !self.layer().locked(), |ui| {
            ui.horizontal(|ui| {
                if action(ui, Icon::FlipX, "Flip H", "Flip horizontally", true, false).clicked() {
                    self.apply(Edit::Transform(Transform::FlipHorizontal));
                }
                if action(ui, Icon::FlipY, "Flip V", "Flip vertically", true, false).clicked() {
                    self.apply(Edit::Transform(Transform::FlipVertical));
                }
            });
            ui.horizontal(|ui| {
                if action(ui, Icon::RotateLeft, "−90°", "Rotate left", true, false).clicked() {
                    self.apply(Edit::Transform(Transform::RotateCcw));
                }
                if action(ui, Icon::RotateRight, "+90°", "Rotate right", true, false).clicked() {
                    self.apply(Edit::Transform(Transform::RotateCw));
                }
            });
            ui.horizontal(|ui| {
                ui.add(
                    egui::DragValue::new(&mut self.resize[0])
                        .range(1..=4096)
                        .prefix("W "),
                );
                ui.add(
                    egui::DragValue::new(&mut self.resize[1])
                        .range(1..=4096)
                        .prefix("H "),
                );
            });
            ui.horizontal(|ui| {
                if ui.button(tr("action.resize")).clicked() {
                    let [width, height] = self.resize;
                    self.apply(Edit::Transform(Transform::Resize { width, height }));
                }
                if ui
                    .button(tr("action.clear"))
                    .on_hover_text("Clear selected pixels  ·  Delete")
                    .clicked()
                {
                    self.apply(Edit::ClearSelectionPixels);
                }
            });
            ui.small("Arrow keys nudge by 1 px");
        });
    }

    fn layers_panel(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            let center = ui.allocate_space(vec2(18., 18.)).1.center();
            Icon::Layers.paint(ui, center, 18., MUTED, MINT);
            heading(ui, tr("panel.layers"));
            ui.colored_label(MUTED, self.editor.layers().len().to_string());
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui
                    .button(tr("label.add_layer"))
                    .on_hover_text(shortcut("New layer  ·  Ctrl+Shift+N"))
                    .clicked()
                {
                    self.apply(Edit::AddLayer);
                }
            });
        });
        let active = self.editor.active_layer();
        let count = self.editor.layers().len();
        let locked = self.layer().locked();
        let can_merge = active > 0
            && !locked
            && self.layer().visible()
            && self.editor.layers()[active - 1].visible()
            && !self.editor.layers()[active - 1].locked();
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 4.;
            for (icon, label, tip, enabled, edit) in [
                (
                    Icon::Stack,
                    "",
                    "Duplicate layer",
                    true,
                    Edit::DuplicateLayer,
                ),
                (
                    Icon::Merge,
                    "Merge",
                    "Merge down into the visible, unlocked layer below",
                    can_merge,
                    Edit::MergeDown,
                ),
                (
                    Icon::Up,
                    "",
                    "Move layer up",
                    !locked && active + 1 < count,
                    Edit::MoveLayer(active + 1),
                ),
                (
                    Icon::Down,
                    "",
                    "Move layer down",
                    !locked && active > 0,
                    Edit::MoveLayer(active.saturating_sub(1)),
                ),
                (
                    Icon::Trash,
                    "",
                    "Delete layer",
                    !locked && count > 1,
                    Edit::DeleteLayer,
                ),
            ] {
                if action(ui, icon, label, tip, enabled, false).clicked() {
                    self.apply(edit);
                }
            }
        });
        let mut chosen = None;
        egui::ScrollArea::vertical()
            .id_salt("stack")
            .max_height((ui.available_height() - 75.0).max(40.0))
            .min_scrolled_height(28.0)
            .auto_shrink([false, false])
            .show(ui, |ui| {
                for (index, layer) in self.editor.layers().iter().enumerate().rev() {
                    ui.push_id(index, |ui| {
                        ui.horizontal(|ui| {
                            // Lay the controls out from the right edge so the
                            // name takes whatever space is left. Fixed offsets
                            // clipped the blend button once its label grew
                            // (longer translations, wider fonts).
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                let (eye, label) = if layer.visible() {
                                    (Icon::Eye, "Hide")
                                } else {
                                    (Icon::Hidden, "Show")
                                };
                                let (lock, tip) = if layer.locked() {
                                    (Icon::Lock, "Unlock layer")
                                } else {
                                    (Icon::Unlock, "Lock layer")
                                };
                                let blend_label = match layer.blend_mode() {
                                    BlendMode::Normal => tr("blend.normal"),
                                    BlendMode::Multiply => tr("blend.multiply"),
                                    BlendMode::Screen => tr("blend.screen"),
                                    BlendMode::Overlay => tr("blend.overlay"),
                                    BlendMode::Darken => tr("blend.darken"),
                                    BlendMode::Lighten => tr("blend.lighten"),
                                    BlendMode::ColorDodge => tr("blend.color_dodge"),
                                    BlendMode::ColorBurn => tr("blend.color_burn"),
                                    BlendMode::Difference => tr("blend.difference"),
                                    BlendMode::Exclusion => tr("blend.exclusion"),
                                };
                                let next = match layer.blend_mode() {
                                    BlendMode::Normal => BlendMode::Multiply,
                                    BlendMode::Multiply => BlendMode::Screen,
                                    BlendMode::Screen => BlendMode::Overlay,
                                    BlendMode::Overlay => BlendMode::Darken,
                                    BlendMode::Darken => BlendMode::Lighten,
                                    BlendMode::Lighten => BlendMode::ColorDodge,
                                    BlendMode::ColorDodge => BlendMode::ColorBurn,
                                    BlendMode::ColorBurn => BlendMode::Difference,
                                    BlendMode::Difference => BlendMode::Exclusion,
                                    BlendMode::Exclusion => BlendMode::Normal,
                                };
                                if ui.button(blend_label).on_hover_text("Blend mode").clicked() {
                                    chosen = Some((index, Some(Edit::SetBlendMode(next))));
                                }
                                let clip_tip = if layer.clipped() {
                                    "Clipped to layer below (click to release)"
                                } else {
                                    "Clip to layer below"
                                };
                                let clip = Button::new("clip").selected(layer.clipped()).small();
                                if ui.add(clip).on_hover_text(clip_tip).clicked() {
                                    chosen =
                                        Some((index, Some(Edit::SetClipped(!layer.clipped()))));
                                }
                                if action(ui, lock, "", tip, true, layer.locked()).clicked() {
                                    chosen = Some((index, Some(Edit::SetLocked(!layer.locked()))));
                                }
                                if action(
                                    ui,
                                    eye,
                                    label,
                                    &format!("{label} {}", layer.name()),
                                    true,
                                    !layer.visible(),
                                )
                                .clicked()
                                {
                                    chosen =
                                        Some((index, Some(Edit::SetVisible(!layer.visible()))));
                                }
                                let name = Button::new(layer.name())
                                    .selected(index == self.editor.active_layer())
                                    .truncate();
                                if ui
                                    .add_sized([ui.available_width(), 26.], name)
                                    .on_hover_text(layer.name())
                                    .clicked()
                                {
                                    chosen = Some((index, None));
                                }
                            });
                        });
                    });
                }
            });
        if let Some((index, edit)) = chosen
            && self.editor.select_layer(index).is_ok()
        {
            self.opacity = None;
            self.name = self.layer().name().to_owned();
            if let Some(edit) = edit {
                self.apply(edit);
            }
        }
        ui.separator();
        ui.add_enabled_ui(!self.layer().locked(), |ui| {
            ui.horizontal(|ui| {
                let field = ui.add(
                    egui::TextEdit::singleline(&mut self.name)
                        .desired_width(148.0)
                        .char_limit(MAX_LAYER_NAME_CHARS),
                );
                if ui.button(tr("action.rename")).clicked()
                    || (field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)))
                {
                    let name = self.name.trim().to_owned();
                    self.apply(Edit::RenameLayer(name));
                }
            });
            ui.horizontal(|ui| {
                ui.label(tr("label.opacity"));
                let mut value = self.opacity.unwrap_or_else(|| self.layer().opacity());
                ui.spacing_mut().slider_width = 122.0;
                let response = ui.add(egui::Slider::new(&mut value, 0..=255).show_value(false));
                ui.monospace(format!("{:3}%", (u32::from(value) * 100 + 127) / 255));
                if response.changed() {
                    self.opacity = Some(value);
                }
                if let Some(value) = self.opacity
                    && !ui.input(|i| i.pointer.primary_down())
                {
                    self.apply(Edit::SetOpacity(value));
                }
            });
        });
    }

    /// Language picker. Switching updates the session immediately, saves the
    /// choice, and loads a CJK fallback font when one is needed.
    fn language_menu(&mut self, ui: &mut Ui) {
        let current = crate::i18n::language();
        ui.menu_button(tr("menu.language"), |ui| {
            for language in crate::i18n::Language::ALL {
                if ui
                    .selectable_label(language == current, language.name())
                    .clicked()
                {
                    crate::i18n::set_language(language);
                    crate::fonts::apply(ui.ctx(), language);
                    self.translator = crate::i18n::Translator::new(language);
                    ui.close();
                }
            }
        });
    }
}
