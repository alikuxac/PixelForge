use super::TransformMode;
use crate::PixelForgeApp;
use eframe::egui::{self, Ui};
use pixelforge_engine::{Edit, LayerContent, Primitive3d, Shape3d};

impl PixelForgeApp {
    pub(super) fn scene_tools(&mut self, ui: &mut Ui) {
        let mut scene = match self.structured_preview() {
            Some(Edit::SetScene3d(scene)) => scene,
            _ => match self.layer().content() {
                LayerContent::Scene3d(scene) => scene.clone(),
                _ => {
                    ui.small("Retained objects on a 3D layer.");
                    if ui.button("New 3D layer").clicked() {
                        self.apply(Edit::AddScene3dLayer);
                        self.select_shape(None);
                    }
                    return;
                }
            },
        };
        ui.small("Click an object, then drag to transform.");
        ui.horizontal(|ui| {
            for (mode, label) in [
                (TransformMode::Move, "Move"),
                (TransformMode::Rotate, "Rotate"),
                (TransformMode::Scale, "Scale"),
            ] {
                ui.selectable_value(&mut self.structured.mode, mode, label);
            }
        });
        let selected = self.selected_shape();
        let label = selected
            .and_then(|id| scene.objects.iter().find(|shape| shape.id == id))
            .map_or("Select object", |shape| shape.name.as_str());
        egui::ComboBox::from_id_salt("scene-object")
            .selected_text(label)
            .width(ui.available_width())
            .show_ui(ui, |ui| {
                if ui
                    .selectable_label(selected.is_none(), "No selection")
                    .clicked()
                {
                    self.select_shape(None);
                }
                for shape in &scene.objects {
                    if ui
                        .selectable_label(selected == Some(shape.id), &shape.name)
                        .clicked()
                    {
                        self.select_shape(Some(shape.id));
                    }
                }
            });
        let enabled = !self.layer().locked() && self.layer().visible() && self.gesture.is_none();
        let mut changed = false;
        ui.add_enabled_ui(enabled, |ui| {
            ui.menu_button("Add primitive", |ui| {
                for (primitive, label) in [
                    (Primitive3d::Cube, "Cube"),
                    (Primitive3d::Sphere, "Sphere"),
                    (Primitive3d::Cylinder, "Cylinder"),
                    (Primitive3d::Plane, "Plane"),
                ] {
                    if ui
                        .add_enabled(scene.objects.len() < 64, egui::Button::new(label))
                        .clicked()
                    {
                        if let Some(id) = scene
                            .objects
                            .iter()
                            .map(|shape| shape.id)
                            .max()
                            .unwrap_or(0)
                            .checked_add(1)
                        {
                            scene.objects.push(Shape3d::new(
                                id,
                                primitive,
                                self.size,
                                self.colors.get(0),
                            ));
                            self.select_shape(Some(id));
                            changed = true;
                        }
                        ui.close();
                    }
                }
            });
            let selected = self.selected_shape();
            if let Some(index) = scene
                .objects
                .iter()
                .position(|shape| Some(shape.id) == selected)
            {
                ui.horizontal(|ui| {
                    if ui.button("Delete object").clicked() {
                        scene.objects.remove(index);
                        self.select_shape(None);
                        changed = true;
                    }
                });
            }
            if let Some(shape) = scene
                .objects
                .iter_mut()
                .find(|shape| Some(shape.id) == self.selected_shape())
            {
                changed |= ui
                    .add(
                        egui::TextEdit::singleline(&mut shape.name)
                            .char_limit(128)
                            .desired_width(f32::INFINITY),
                    )
                    .changed();
                changed |= ui.checkbox(&mut shape.visible, "Visible object").changed();
                changed |= ui
                    .color_edit_button_srgba_unmultiplied(&mut shape.color)
                    .changed();
                egui::Grid::new("shape-transform")
                    .num_columns(2)
                    .show(ui, |ui| {
                        for (index, axis) in ["X", "Y", "Z"].into_iter().enumerate() {
                            ui.label(format!("Position {axis}"));
                            changed |= ui
                                .add(
                                    egui::DragValue::new(&mut shape.position[index])
                                        .range(-8192..=8192),
                                )
                                .changed();
                            ui.end_row();
                        }
                        for (index, axis) in ["X", "Y", "Z"].into_iter().enumerate() {
                            ui.label(format!("Rotate {axis}"));
                            changed |= ui
                                .add(
                                    egui::DragValue::new(&mut shape.rotation[index])
                                        .range(-360..=360),
                                )
                                .changed();
                            ui.end_row();
                        }
                        for (index, axis) in ["X", "Y", "Z"].into_iter().enumerate() {
                            ui.label(format!("Size {axis}"));
                            changed |= ui
                                .add(egui::DragValue::new(&mut shape.size[index]).range(1..=4096))
                                .changed();
                            ui.end_row();
                        }
                    });
            }
            egui::CollapsingHeader::new("Camera").show(ui, |ui| {
                egui::Grid::new("scene-camera")
                    .num_columns(2)
                    .show(ui, |ui| {
                        ui.label("Yaw");
                        changed |= ui
                            .add(egui::DragValue::new(&mut scene.camera.yaw).range(-360..=360))
                            .changed();
                        ui.end_row();
                        ui.label("Pitch");
                        changed |= ui
                            .add(egui::DragValue::new(&mut scene.camera.pitch).range(-89..=89))
                            .changed();
                        ui.end_row();
                        ui.label("Zoom %");
                        changed |= ui
                            .add(egui::DragValue::new(&mut scene.camera.zoom).range(10..=800))
                            .changed();
                        ui.end_row();
                        for (index, axis) in ["X", "Y"].into_iter().enumerate() {
                            ui.label(format!("Offset {axis}"));
                            changed |= ui
                                .add(
                                    egui::DragValue::new(&mut scene.camera.offset[index])
                                        .range(-32768..=32768),
                                )
                                .changed();
                            ui.end_row();
                        }
                    });
                if ui.button("Reset camera").clicked() {
                    scene.camera = Default::default();
                    changed = true;
                }
            });
        });
        if changed {
            self.preview_structured(Edit::SetScene3d(scene));
        }
    }
}
