use super::{ColorAdjust, CustomKind, Dialog, EffectKind, Output, Replace};
use crate::PixelForgeApp;
use crate::i18n::tr;
use crate::panels::ACCENT;
use eframe::egui::{self, ViewportCommand};
use pixelforge_formats as formats;

impl PixelForgeApp {
    pub fn show_dialog(&mut self, ctx: &egui::Context) {
        let name = self
            .files
            .source
            .as_ref()
            .and_then(|p| p.file_name())
            .and_then(|s| s.to_str())
            .unwrap_or("Untitled");
        let title = format!(
            "{}{name} \u{2014} {}",
            if self.dirty() { "*" } else { "" },
            crate::help::app_name()
        );
        if self.files.title != title {
            ctx.send_viewport_cmd(ViewportCommand::Title(title.clone()));
            self.files.title = title;
        }
        let Some(mut dialog) = self.dialog.take() else {
            return;
        };
        self.timeline.stop();
        let mut proceed = false;
        let mut save = false;
        let mut discard_draft = None;
        let mut welcome: Option<crate::welcome::Choice> = None;
        let response =
            egui::Modal::new(egui::Id::new(std::mem::discriminant(&dialog))).show(ctx, |ui| {
                ui.set_width(350.);
                match &mut dialog {
                    Dialog::About | Dialog::Shortcuts | Dialog::Updates => self.help_dialog(ui, &mut dialog),
                    Dialog::Welcome => {
                        ui.set_width(460.);
                        welcome = crate::welcome::ui(self, ui);
                    }
                    Dialog::CloseWarning(message) => {
                        ui.heading("Recovery file cleanup failed");
                        ui.label(message.as_str());
                        proceed = ui.button("Close anyway").clicked();
                    }
                    Dialog::Recover(draft) => {
                        ui.heading("Recover unsaved artwork?");
                        ui.label(draft.description());
                        ui.label("Recover opens an untitled copy. Save it as a new project. Later keeps the recovery file for the next launch.");
                        ui.horizontal_wrapped(|ui| {
                            proceed = ui.button("Recover").clicked();
                            if self.more_drafts() && ui.button("Skip this file").clicked() {
                                discard_draft = Some(false);
                            }
                            if ui.button("Discard recovery file").clicked() {
                                discard_draft = Some(true);
                            }
                        });
                    }
                    Dialog::New(size) => {
                        ui.heading(tr("dialog.new.heading"));
                        ui.horizontal(|ui| {
                            for (label, value) in ["Width", "Height"].into_iter().zip(size) {
                                ui.label(label);
                                ui.add(egui::DragValue::new(value).range(1..=1024).suffix(" px"));
                            }
                        });
                        proceed = ui.button(tr("action.create")).clicked();
                    }
                    Dialog::Sheet(columns) => {
                        ui.heading(tr("dialog.sheet.heading"));
                        let count = self.editor.frame_count();
                        ui.horizontal(|ui| {
                            ui.label(tr("label.columns"));
                            ui.add(egui::DragValue::new(columns).range(1..=count));
                            ui.label(format!(
                                "{} \u{00d7} {} px",
                                self.size[0] as usize * *columns,
                                self.size[1] as usize * count.div_ceil(*columns)
                            ));
                        });
                        ui.label("Frames run left to right, then top to bottom.");
                        proceed = ui.button("Export PNG\u{2026}").clicked();
                    }
                    Dialog::CustomExport {
                        kind,
                        config,
                    } => {
                        ui.heading(tr("dialog.custom_export.heading"));
                        ui.horizontal(|ui| {
                            ui.label(tr("label.format"));
                            ui.radio_value(kind, CustomKind::Png, "PNG sequence");
                            ui.radio_value(kind, CustomKind::Gif, "Animated GIF");
                            ui.radio_value(kind, CustomKind::Sheet(1), "Sprite sheet");
                        });
                        ui.horizontal(|ui| {
                            ui.label(tr("dialog.custom_export.scale"));
                        let mut is_percent = matches!(config.scale, formats::ScaleMode::Percent(_));
                            ui.radio_value(&mut is_percent, true, tr("dialog.custom_export.scale_percent"));
                            ui.radio_value(&mut is_percent, false, tr("dialog.custom_export.scale_size"));
                        if is_percent {
                            let mut percent = match config.scale {
                                formats::ScaleMode::Percent(p) => p,
                                _ => 100,
                            };
                            ui.add(egui::DragValue::new(&mut percent).range(1..=1000).suffix("%"));
                            config.scale = formats::ScaleMode::Percent(percent);
                        } else {
                            let (w, h) = match config.scale {
                                formats::ScaleMode::Custom { width, height } => (width, height),
                                _ => (100, 100),
                            };
                            config.scale = formats::ScaleMode::Custom { width: w, height: h };
                        }
                        });
                        if let formats::ScaleMode::Custom { width, height } = &mut config.scale {
                            ui.horizontal(|ui| {
                                ui.label(tr("dialog.custom_export.scale_size"));
                                ui.add(egui::DragValue::new(width).range(1..=4096).suffix(" px"));
                                ui.add(
                                    egui::DragValue::new(height).range(1..=4096).suffix(" px"),
                                );
                            });
                        }
                        let mut bg = config.background.map(|c| c as f32 / 255.0);
                        ui.color_edit_button_rgba_unmultiplied(&mut bg);
                        config.background = bg.map(|c| (c * 255.0) as u8);
                        ui.label(tr("dialog.custom_export.background"));
                        ui.horizontal(|ui| {
                            ui.label(tr("dialog.custom_export.frames"));
                            ui.radio_value(
                                &mut config.frame_range,
                                formats::FrameRange::All,
                                tr("dialog.custom_export.frames_all"),
                            );
                            ui.radio_value(
                                &mut config.frame_range,
                                formats::FrameRange::Range { from: 0, to: 0 },
                                tr("dialog.custom_export.frames_range"),
                            );
                        });
                        if let formats::FrameRange::Range { from, to } = &mut config.frame_range {
                            let count = self.editor.frame_count();
                            ui.horizontal(|ui| {
                                ui.add(egui::DragValue::new(from).range(0..=count.saturating_sub(1)));
                                ui.label("\u{2026}");
                                ui.add(egui::DragValue::new(to).range(0..=count.saturating_sub(1)));
                            });
                        }
                        ui.label(tr("dialog.custom_export.naming"));
                        ui.text_edit_singleline(&mut config.naming);
                        let frame_count = config.frame_indices(self.editor.frame_count()).len();
                        ui.label(format!("{} {}", frame_count, tr("dialog.custom_export.export")));
                        proceed = ui.button("Choose folder\u{2026}").clicked();
                    }
                    Dialog::AdjustColor(adjust) => {
                        let ColorAdjust {
                            hue_degrees,
                            saturation_multiplier,
                            brightness,
                            contrast,
                            red,
                            green,
                            blue,
                        } = adjust;
                        ui.heading(tr("dialog.adjust_color.heading"));
                        ui.label(tr("dialog.adjust_color.hue_saturation"));
                        ui.horizontal(|ui| {
                            ui.label(tr("dialog.adjust_color.hue"));
                            ui.add(
                                egui::DragValue::new(hue_degrees)
                                    .range(-180..=180)
                                    .suffix("\u{00b0}"),
                            );
                        });
                        ui.horizontal(|ui| {
                            ui.label(tr("dialog.adjust_color.saturation"));
                            ui.add(
                                egui::DragValue::new(saturation_multiplier)
                                    .range(0.0..=3.0)
                                    .speed(0.01),
                            );
                        });
                        ui.separator();
                        ui.label(tr("dialog.adjust_color.brightness_contrast"));
                        ui.horizontal(|ui| {
                            ui.label(tr("dialog.adjust_color.brightness"));
                            ui.add(egui::DragValue::new(brightness).range(-100..=100));
                        });
                        ui.horizontal(|ui| {
                            ui.label(tr("dialog.adjust_color.contrast"));
                            ui.add(egui::DragValue::new(contrast).range(-100..=100));
                        });
                        ui.separator();
                        ui.label(tr("dialog.adjust_color.color_balance"));
                        ui.horizontal(|ui| {
                            ui.label(tr("dialog.adjust_color.red"));
                            ui.add(egui::DragValue::new(red).range(-100..=100));
                        });
                        ui.horizontal(|ui| {
                            ui.label(tr("dialog.adjust_color.green"));
                            ui.add(egui::DragValue::new(green).range(-100..=100));
                        });
                        ui.horizontal(|ui| {
                            ui.label(tr("dialog.adjust_color.blue"));
                            ui.add(egui::DragValue::new(blue).range(-100..=100));
                        });
                        ui.separator();
                        proceed = ui.button(tr("dialog.adjust_color.apply")).clicked();
                    }
                    Dialog::Outline(color) => {
                        ui.heading(tr("dialog.outline.heading"));
                        ui.label(tr("dialog.outline.color"));
                        ui.color_edit_button_rgba_unmultiplied(color);
                        ui.separator();
                        proceed = ui.button(tr("dialog.outline.apply")).clicked();
                    }
                    Dialog::ReplaceColor { from, to } => {
                        ui.heading(tr("dialog.replace_color.heading"));
                        ui.label(tr("dialog.replace_color.from"));
                        ui.color_edit_button_rgba_unmultiplied(from);
                        ui.label(tr("dialog.replace_color.to"));
                        ui.color_edit_button_rgba_unmultiplied(to);
                        ui.separator();
                        proceed = ui.button(tr("dialog.replace_color.apply")).clicked();
                    }
                    Dialog::Text { text, scale, .. } => {
                        ui.heading(tr("dialog.text.heading"));
                        ui.label(tr("dialog.text.content"));
                        ui.text_edit_multiline(text);
                        ui.horizontal(|ui| {
                            ui.label(tr("dialog.text.scale"));
                            ui.add(egui::DragValue::new(scale).range(1..=16));
                        });
                        ui.separator();
                        proceed = ui.button(tr("dialog.text.apply")).clicked();
                    }
                    Dialog::Effects(choice) => {
                        ui.heading(tr("dialog.effects.heading"));
                        for (kind, label) in [
                            (EffectKind::Invert, tr("effect.invert")),
                            (EffectKind::Desaturate, tr("effect.desaturate")),
                            (EffectKind::Posterize, tr("effect.posterize")),
                            (EffectKind::Threshold, tr("effect.threshold")),
                            (EffectKind::Blur, tr("effect.blur")),
                            (EffectKind::Sharpen, tr("effect.sharpen")),
                            (EffectKind::Noise, tr("effect.noise")),
                        ] {
                            ui.radio_value(&mut choice.kind, kind, label);
                        }
                        ui.separator();
                        match choice.kind {
                            EffectKind::Posterize => {
                                ui.horizontal(|ui| {
                                    ui.label(tr("dialog.effects.levels"));
                                    ui.add(egui::DragValue::new(&mut choice.amount).range(2..=8));
                                });
                            }
                            EffectKind::Threshold => {
                                ui.horizontal(|ui| {
                                    ui.label(tr("dialog.effects.level"));
                                    ui.add(egui::DragValue::new(&mut choice.amount).range(0..=255));
                                });
                            }
                            EffectKind::Blur => {
                                ui.horizontal(|ui| {
                                    ui.label(tr("dialog.effects.radius"));
                                    ui.add(egui::DragValue::new(&mut choice.amount).range(1..=32));
                                });
                            }
                            EffectKind::Noise => {
                                ui.horizontal(|ui| {
                                    ui.label(tr("dialog.effects.amount"));
                                    ui.add(egui::DragValue::new(&mut choice.amount).range(1..=128));
                                });
                                ui.horizontal(|ui| {
                                    ui.label(tr("dialog.effects.seed"));
                                    ui.add(egui::DragValue::new(&mut choice.seed));
                                });
                            }
                            _ => (),
                        }
                        ui.separator();
                        proceed = ui.button(tr("dialog.effects.apply")).clicked();
                    }
                    Dialog::ResizeCanvas {
                        width,
                        height,
                        anchor,
                    } => {
                        ui.heading(tr("dialog.resize_canvas.heading"));
                        ui.horizontal(|ui| {
                            ui.label(tr("label.width"));
                            ui.add(egui::DragValue::new(width).range(1..=4096));
                            ui.label(tr("label.height"));
                            ui.add(egui::DragValue::new(height).range(1..=4096));
                        });
                        ui.label(tr("dialog.resize_canvas.anchor"));
                        ui.horizontal(|ui| {
                            for (value, label) in [
                                (0u8, tr("dialog.resize_canvas.top_left")),
                                (1, tr("dialog.resize_canvas.center")),
                                (2, tr("dialog.resize_canvas.bottom_right")),
                            ] {
                                ui.radio_value(anchor, value, label);
                            }
                        });
                        ui.separator();
                        proceed = ui.button(tr("dialog.resize_canvas.apply")).clicked();
                    }
                    Dialog::ScaleCanvas { factor } => {
                        ui.heading(tr("dialog.scale_canvas.heading"));
                        ui.horizontal(|ui| {
                            ui.label(tr("dialog.scale_canvas.factor"));
                            ui.add(egui::DragValue::new(factor).range(2..=16));
                        });
                        ui.separator();
                        proceed = ui.button(tr("dialog.scale_canvas.apply")).clicked();
                    }
                    Dialog::Notice(title, message) => {
                        ui.heading(title.as_str());
                        egui::ScrollArea::vertical()
                            .max_height(260.)
                            .show(ui, |ui| {
                                ui.label(message.as_str());
                            });
                    }
                    Dialog::Confirm(_) => {
                        ui.heading(tr("dialog.confirm.heading"));
                        ui.label(
                            "Unsaved artwork and palette changes will be lost if you discard them.",
                        );
                        ui.separator();
                        ui.horizontal(|ui| {
                            ui.set_min_width(0.0);
                            if ui.button(tr("action.cancel")).clicked() {
                                ui.close();
                            }
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    if ui
                                        .add(
                                            egui::Button::new(tr("action.save_changes")).fill(ACCENT),
                                        )
                                        .clicked()
                                    {
                                        save = true;
                                        ui.close();
                                    }
                                    if ui.button(tr("action.dont_save")).clicked() {
                                        proceed = true;
                                        ui.close();
                                    }
                                },
                            );
                        });
                    }
                    Dialog::Tags(form) => self.tag_dialog(ui, form),
                }
                if !matches!(dialog, Dialog::Confirm(_))
                    && ui
                        .button(match dialog {
                            Dialog::Notice(..) | Dialog::Tags(_) | Dialog::About | Dialog::Shortcuts | Dialog::Updates | Dialog::Welcome => tr("action.close"),
                            Dialog::Recover(_) => "Later",
                            _ => tr("action.cancel"),
                        })
                        .clicked()
                {
                    ui.close();
                }
            });
        if let Some(choice) = welcome {
            match choice {
                crate::welcome::Choice::New => self.new_dialog(),
                crate::welcome::Choice::Open => self.open_dialog(),
                crate::welcome::Choice::Recent(path) => {
                    self.request(Replace::Open(path));
                }
                crate::welcome::Choice::ClearRecent => {
                    self.recent.clear();
                    self.dialog = Some(Dialog::Welcome);
                }
            }
            return;
        }
        if proceed || save || discard_draft.is_some() {
            match dialog {
                Dialog::CloseWarning(_) => self.files.closing = true,
                Dialog::Recover(draft) => {
                    if let Some(discard) = discard_draft {
                        self.next_draft(draft, discard);
                    } else if let Err(error) = self.restore(draft) {
                        self.dialog = Some(Dialog::Notice(
                            "Could not recover artwork".into(),
                            format!("The recovery file was kept.\n{error:#}"),
                        ));
                    }
                }
                Dialog::New(size) => self.replace(Replace::New(size)),
                Dialog::Confirm(action) => {
                    if !save || self.save(false) {
                        self.perform(action);
                    }
                }
                Dialog::Sheet(columns) => {
                    self.export(Output::Sheet(columns));
                }
                Dialog::CustomExport { kind, ref config } => {
                    let Some(folder) = rfd::FileDialog::new().pick_folder() else {
                        return;
                    };
                    let frames = config.frame_indices(self.editor.frame_count());
                    let padding = frames.len().max(1).to_string().len();
                    for (seq, &frame_index) in frames.iter().enumerate() {
                        let name = config.naming.replace("{n}", &format!("{:0padding$}", seq));
                        let ext = match kind {
                            CustomKind::Png | CustomKind::Sheet(_) => "png",
                            CustomKind::Gif => "gif",
                        };
                        let path = folder.join(format!("{name}.{ext}"));
                        match kind {
                            CustomKind::Png => {
                                let Ok(file) = std::fs::File::create(&path) else {
                                    continue;
                                };
                                if let Err(err) = formats::export_png_custom(
                                    &self.editor,
                                    config,
                                    frame_index,
                                    file,
                                ) {
                                    self.dialog = Some(Dialog::Notice(
                                        "Export failed".into(),
                                        err.to_string(),
                                    ));
                                    return;
                                }
                            }
                            CustomKind::Gif => {
                                let Ok(file) = std::fs::File::create(&path) else {
                                    continue;
                                };
                                if let Err(err) =
                                    formats::export_gif_custom(&self.editor, config, file)
                                {
                                    self.dialog = Some(Dialog::Notice(
                                        "Export failed".into(),
                                        err.to_string(),
                                    ));
                                    return;
                                }
                            }
                            CustomKind::Sheet(columns) => {
                                let Ok(file) = std::fs::File::create(&path) else {
                                    continue;
                                };
                                if let Err(err) = formats::export_sheet_custom(
                                    &self.editor,
                                    config,
                                    columns,
                                    file,
                                ) {
                                    self.dialog = Some(Dialog::Notice(
                                        "Export failed".into(),
                                        err.to_string(),
                                    ));
                                    return;
                                }
                            }
                        }
                    }
                }
                Dialog::AdjustColor(adjust) => self.apply_color_adjust(adjust),
                Dialog::Outline(color) => {
                    let rgba = color.map(|c| (c.clamp(0.0, 1.0) * 255.0).round() as u8);
                    self.apply(pixelforge_engine::Edit::Outline(rgba));
                }
                Dialog::ReplaceColor { from, to } => {
                    let rgba = |c: [f32; 4]| c.map(|v| (v.clamp(0.0, 1.0) * 255.0).round() as u8);
                    self.apply(pixelforge_engine::Edit::ReplaceColor {
                        from: rgba(from),
                        to: rgba(to),
                    });
                }
                Dialog::Text {
                    text,
                    scale,
                    at,
                    color,
                } => {
                    self.apply(pixelforge_engine::Edit::Text {
                        text,
                        at,
                        color,
                        scale,
                    });
                }
                Dialog::Effects(choice) => {
                    self.apply(pixelforge_engine::Edit::Effect(choice.effect()));
                }
                Dialog::ResizeCanvas {
                    width,
                    height,
                    anchor,
                } => {
                    self.apply(pixelforge_engine::Edit::ResizeCanvas {
                        width,
                        height,
                        anchor,
                    });
                }
                Dialog::ScaleCanvas { factor } => {
                    self.apply(pixelforge_engine::Edit::ScaleCanvas { factor });
                }
                _ => (),
            }
        } else if !response.should_close() {
            self.dialog = Some(dialog);
        }
        if self.files.closing {
            ctx.send_viewport_cmd(ViewportCommand::Close);
        }
    }
}
