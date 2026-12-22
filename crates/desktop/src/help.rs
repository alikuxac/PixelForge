use crate::theme::palette;
use crate::{Dialog, PixelForgeApp, TOOLS, icons};
use eframe::egui::{self, RichText, Ui};
mod updates;
pub use updates::Updates;

const VERSION: &str = env!("CARGO_PKG_VERSION");
const CHANNEL: &str = env!("PIXELFORGE_CHANNEL");
const BUILD_COMMIT: &str = env!("PIXELFORGE_BUILD_COMMIT");
const BETA_WARNING: &str =
    "Beta (Dev) builds may contain bugs. Please submit an issue in the repository's Issues tab.";
pub fn app_name() -> &'static str {
    if CHANNEL == "stable" {
        "PixelForge"
    } else {
        "PixelForge Development"
    }
}
const REPOSITORY: &str = env!("CARGO_PKG_REPOSITORY");

fn beta_notice(ui: &mut Ui) {
    ui.colored_label(palette(ui).accent, BETA_WARNING);
    ui.hyperlink_to("Report an issue", format!("{REPOSITORY}/issues"));
}

pub fn shortcut(label: &str) -> String {
    if cfg!(target_os = "macos") {
        label.replace("Ctrl+", "Cmd+")
    } else {
        label.to_owned()
    }
}

impl PixelForgeApp {
    pub fn help_menu(&mut self, ui: &mut Ui) {
        ui.menu_button(crate::i18n::tr("menu.help"), |ui| {
            if ui
                .add(egui::Button::new(crate::i18n::tr("help.shortcuts")).shortcut_text("F1"))
                .clicked()
            {
                self.dialog = Some(Dialog::Shortcuts);
                ui.close();
            }
            if ui.button(crate::i18n::tr("help.updates")).clicked() {
                self.updates.start(ui.ctx());
                self.dialog = Some(Dialog::Updates);
                ui.close();
            }
            if ui.button(crate::i18n::tr("help.about")).clicked() {
                self.dialog = Some(Dialog::About);
                ui.close();
            }
        });
    }

    pub fn help_dialog(&mut self, ui: &mut Ui, dialog: &mut Dialog) {
        match dialog {
            Dialog::About => {
                ui.horizontal(|ui| {
                    icons::logo(ui, 64.);
                    ui.vertical(|ui| {
                        ui.heading(
                            RichText::new("PixelForge")
                                .color(palette(ui).accent)
                                .size(23.),
                        );
                        let version = if CHANNEL == "stable" {
                            format!("Version {VERSION} · Stable")
                        } else {
                            format!("Version {VERSION} · Beta (Dev)")
                        };
                        ui.label(format!(
                            "{version}  ·  {} / {}",
                            std::env::consts::OS,
                            std::env::consts::ARCH
                        ));
                    });
                });
                ui.separator();
                ui.label("A pixel art and animation editor built with Rust, egui and wgpu.");
                ui.hyperlink_to("PixelForge on GitHub", REPOSITORY);
                if CHANNEL != "stable" {
                    beta_notice(ui);
                    if !BUILD_COMMIT.is_empty() {
                        ui.small(format!("Build {}", &BUILD_COMMIT[..7]));
                    }
                }
                ui.colored_label(
                    palette(ui).muted,
                    "Third-party licenses are included with the application.",
                );
                ui.horizontal(|ui| {
                    if ui.button("Keyboard shortcuts").clicked() {
                        *dialog = Dialog::Shortcuts;
                    }
                    if ui.button(crate::i18n::tr("help.updates")).clicked() {
                        self.updates.start(ui.ctx());
                        *dialog = Dialog::Updates;
                    }
                });
            }
            Dialog::Updates => self.updates.ui(ui),
            Dialog::Shortcuts => {
                ui.heading(crate::i18n::tr("help.shortcuts"));
                ui.label("Hold Shift with a tool key to assign it to the right mouse button.");
                egui::ScrollArea::vertical()
                    .max_height(315.)
                    .show(ui, |ui| {
                        egui::Grid::new("shortcut-list")
                            .num_columns(2)
                            .spacing([22., 6.])
                            .striped(true)
                            .show(ui, |ui| {
                                for (_, name, key) in TOOLS {
                                    ui.label(name);
                                    ui.colored_label(palette(ui).accent, key.name());
                                    ui.end_row();
                                }
                                for (name, key) in [
                                    ("New / Open", "Ctrl+N / Ctrl+O"),
                                    ("Save / Save as", "Ctrl+S / Ctrl+Shift+S"),
                                    ("Export PNG", "Ctrl+E"),
                                    ("Undo / Redo", "Ctrl+Z / Ctrl+Shift+Z"),
                                    ("New layer", "Ctrl+Shift+N"),
                                    ("Swap colors", "X"),
                                    ("Cut / Copy / Paste", "Ctrl+X / Ctrl+C / Ctrl+V"),
                                    ("Select all / Deselect", "Ctrl+A / Ctrl+D"),
                                    ("Nudge selection", "Arrow keys"),
                                    ("Clear pixels", "Delete"),
                                    ("Cancel", "Esc"),
                                    ("Zoom / Fit", "+ or − / Home"),
                                    ("Pan", "Space + drag"),
                                    ("Pixel grid / Tile mode", "G / T"),
                                    ("Toggle panels", "F4"),
                                    ("Add / Duplicate frame", "F / Shift+F"),
                                    ("Previous / Next frame", ", / ."),
                                    ("Play / Pause", "Enter"),
                                ] {
                                    ui.label(name);
                                    ui.colored_label(palette(ui).accent, shortcut(key));
                                    ui.end_row();
                                }
                            });
                    });
            }
            _ => unreachable!(),
        }
        ui.separator();
    }
}
