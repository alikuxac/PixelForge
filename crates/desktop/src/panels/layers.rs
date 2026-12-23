use super::heading;
use crate::theme::palette;
use crate::{
    PixelForgeApp,
    help::shortcut,
    i18n::tr,
    icons::{Icon, action},
};
use eframe::egui::{self, Align, Button, Layout, Ui, vec2};
use pixelforge_engine::{BlendMode, Edit, MAX_LAYER_NAME_CHARS};

impl PixelForgeApp {
    pub(super) fn layers_panel(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            let center = ui.allocate_space(vec2(18., 18.)).1.center();
            Icon::Layers.paint(ui, center, 18., palette(ui).muted, palette(ui).secondary);
            heading(ui, tr("panel.layers"));
            ui.colored_label(palette(ui).muted, self.editor.layers().len().to_string());
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui
                    .button(tr("label.add_layer"))
                    .on_hover_text(shortcut("New layer  ·  Ctrl+Shift+N"))
                    .clicked()
                {
                    self.apply(Edit::AddLayer);
                }
                ui.menu_button("New type", |ui| {
                    if ui.button("3D layer").clicked() {
                        self.apply(Edit::AddScene3dLayer);
                        self.tools[0] = crate::Tool::Shape3d;
                        ui.close();
                    }
                    if ui.button("Tilemap layer").clicked() {
                        self.apply(Edit::AddTilemapLayer { tile_size: [8, 8] });
                        self.tools[0] = crate::Tool::TileProperties;
                        ui.close();
                    }
                });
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
}
