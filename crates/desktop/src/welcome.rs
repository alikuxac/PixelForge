use crate::theme::palette;
use crate::{Dialog, PixelForgeApp, i18n::tr};
use eframe::egui;
use std::{
    fs,
    io::{self, Write},
    path::{Path, PathBuf},
};

pub(super) const MAX_RECENT: usize = 8;
const MAX_BYTES: u64 = 64 * 1024;

#[derive(Default)]
pub(super) struct Recent {
    file: Option<PathBuf>,
    entries: Vec<PathBuf>,
}

impl Recent {
    pub(super) fn load() -> Self {
        let file = crate::recovery::directory()
            .ok()
            .and_then(|dir| dir.parent().map(|parent| parent.join("recent-projects")));
        let mut recent = Self {
            file,
            entries: Vec::new(),
        };
        recent.read();
        recent
    }

    #[cfg(test)]
    pub(super) fn at(file: PathBuf) -> Self {
        let mut recent = Self {
            file: Some(file),
            entries: Vec::new(),
        };
        recent.read();
        recent
    }

    pub(super) fn entries(&self) -> &[PathBuf] {
        &self.entries
    }

    fn read(&mut self) {
        let Some(file) = &self.file else {
            return;
        };
        let Ok(meta) = fs::metadata(file) else {
            return;
        };
        if !meta.is_file() || meta.len() > MAX_BYTES {
            return;
        }
        let Ok(text) = fs::read_to_string(file) else {
            return;
        };
        self.entries = text
            .lines()
            .map(str::trim)
            .filter(|line| !line.is_empty())
            .map(PathBuf::from)
            .filter(|path| path.is_file())
            .take(MAX_RECENT)
            .collect();
    }

    fn write(&self) {
        let Some(file) = &self.file else {
            return;
        };
        let Some(directory) = file.parent() else {
            return;
        };
        let save = || -> io::Result<()> {
            fs::create_dir_all(directory)?;
            let mut temp = tempfile::NamedTempFile::new_in(directory)?;
            for path in &self.entries {
                writeln!(temp, "{}", path.display())?;
            }
            temp.persist(file)?;
            Ok(())
        };
        let _ = save();
    }

    pub(super) fn record(&mut self, path: &Path) {
        let path = path.to_owned();
        self.entries
            .retain(|entry| entry != &path && entry.is_file());
        self.entries.insert(0, path);
        self.entries.truncate(MAX_RECENT);
        self.write();
    }

    pub(super) fn clear(&mut self) {
        self.entries.clear();
        self.write();
    }
}

pub(super) enum Choice {
    New,
    Open,
    Recent(PathBuf),
    ClearRecent,
}

impl PixelForgeApp {
    pub(super) fn welcome_on_start(&mut self) {
        self.recent = Recent::load();
        self.open_welcome();
    }

    pub(super) fn open_welcome(&mut self) {
        if self.dialog.is_none() {
            self.dialog = Some(Dialog::Welcome);
        }
    }
}

pub(super) fn ui(app: &PixelForgeApp, ui: &mut egui::Ui) -> Option<Choice> {
    let p = palette(ui);
    let mut choice = None;
    ui.label(egui::RichText::new(tr("welcome.start")).size(23.).strong());
    ui.label(egui::RichText::new(tr("welcome.subtitle")).color(p.muted));
    ui.add_space(18.);
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 10.;
        let width = (ui.available_width() - 10.) / 2.;
        if action(ui, width, true).clicked() {
            choice = Some(Choice::New);
        }
        if action(ui, width, false).clicked() {
            choice = Some(Choice::Open);
        }
    });
    ui.add_space(18.);
    ui.horizontal(|ui| {
        ui.label(egui::RichText::new(tr("welcome.recent")).strong());
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if !app.recent.entries().is_empty()
                && ui
                    .small_button(tr("welcome.clear"))
                    .on_hover_text(tr("welcome.clear_tip"))
                    .clicked()
            {
                choice = Some(Choice::ClearRecent);
            }
        });
    });
    ui.add_space(3.);
    if app.recent.entries().is_empty() {
        egui::Frame::new()
            .fill(p.chrome)
            .stroke(egui::Stroke::new(1., p.edge))
            .corner_radius(7)
            .inner_margin(18)
            .show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                ui.vertical_centered(|ui| {
                    ui.add_space(12.);
                    ui.label(egui::RichText::new(tr("welcome.no_recent")).strong());
                    ui.label(egui::RichText::new(tr("welcome.recent_hint")).color(p.muted));
                    ui.add_space(12.);
                });
            });
    } else {
        egui::ScrollArea::vertical()
            .id_salt("welcome-recent")
            .max_height(212.)
            .auto_shrink([false, true])
            .show(ui, |ui| {
                for path in app.recent.entries() {
                    if recent_row(ui, path).clicked() {
                        choice = Some(Choice::Recent(path.clone()));
                    }
                }
            });
    }
    ui.add_space(14.);
    ui.separator();
    ui.add_space(6.);
    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
        if ui
            .add_sized([96., 32.], egui::Button::new(tr("action.close")))
            .clicked()
        {
            ui.close();
        }
    });
    choice
}

fn action(ui: &mut egui::Ui, width: f32, new: bool) -> egui::Response {
    let p = palette(ui);
    let title = tr(if new { "welcome.new" } else { "welcome.open" });
    let description = tr(if new {
        "welcome.new_hint"
    } else {
        "welcome.open_hint"
    });
    let response = ui.add_sized(
        [width, 90.],
        egui::Button::new("")
            .fill(if new { p.accent_fill } else { p.surface })
            .stroke(egui::Stroke::new(
                1.,
                if new { p.accent } else { p.control_edge },
            ))
            .corner_radius(8),
    );
    response.widget_info(|| {
        egui::WidgetInfo::labeled(egui::WidgetType::Button, ui.is_enabled(), title)
    });
    let rect = response.rect;
    let painter = ui
        .painter()
        .with_clip_rect(rect.shrink(6.).intersect(ui.clip_rect()));
    let ink = if new { p.accent } else { p.text };
    if response.hovered() || response.has_focus() {
        painter.rect_stroke(
            rect.shrink(2.),
            6,
            egui::Stroke::new(1.5, ink),
            egui::StrokeKind::Inside,
        );
    }
    let center = rect.min + egui::vec2(26., 31.);
    let stroke = egui::Stroke::new(1.8, ink);
    if new {
        painter.rect_stroke(
            egui::Rect::from_center_size(center, egui::vec2(22., 24.)),
            3,
            stroke,
            egui::StrokeKind::Inside,
        );
        painter.line_segment(
            [center - egui::vec2(5., 0.), center + egui::vec2(5., 0.)],
            stroke,
        );
        painter.line_segment(
            [center - egui::vec2(0., 5.), center + egui::vec2(0., 5.)],
            stroke,
        );
    } else {
        painter.add(egui::Shape::line(
            [
                (-11., 10.),
                (-11., -10.),
                (-3., -10.),
                (0., -6.),
                (11., -6.),
                (11., 10.),
                (-11., 10.),
            ]
            .into_iter()
            .map(|(x, y)| center + egui::vec2(x, y))
            .collect(),
            stroke,
        ));
    }
    painter.text(
        rect.min + egui::vec2(50., 19.),
        egui::Align2::LEFT_TOP,
        title,
        egui::FontId::proportional(16.),
        ink,
    );
    let galley = painter.layout(
        description.to_owned(),
        egui::FontId::proportional(12.),
        p.muted,
        (width - 64.).max(1.),
    );
    painter.galley(rect.min + egui::vec2(50., 44.), galley, p.muted);
    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}

fn recent_row(ui: &mut egui::Ui, path: &Path) -> egui::Response {
    let p = palette(ui);
    let name = path
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| path.display().to_string());
    let folder = path
        .parent()
        .map(|parent| parent.display().to_string())
        .unwrap_or_default();
    let response = ui.add_sized(
        [ui.available_width(), 48.],
        egui::Button::new("").corner_radius(6),
    );
    response.widget_info(|| {
        egui::WidgetInfo::labeled(egui::WidgetType::Button, ui.is_enabled(), &name)
    });
    let rect = response.rect;
    let painter = ui.painter();
    let icon = egui::Rect::from_min_size(rect.min + egui::vec2(14., 13.), egui::vec2(18., 22.));
    painter.rect_stroke(
        icon,
        2,
        egui::Stroke::new(1.3, p.muted),
        egui::StrokeKind::Inside,
    );
    painter.line_segment(
        [
            icon.min + egui::vec2(4., 8.),
            icon.min + egui::vec2(14., 8.),
        ],
        egui::Stroke::new(1., p.muted),
    );
    painter.line_segment(
        [
            icon.min + egui::vec2(4., 13.),
            icon.min + egui::vec2(11., 13.),
        ],
        egui::Stroke::new(1., p.muted),
    );
    let text_rect = rect.shrink2(egui::vec2(44., 0.));
    let painter = painter.with_clip_rect(text_rect.intersect(ui.clip_rect()));
    for (text, y, font_size, color) in [(name, 7., 14., p.text), (folder, 27., 11.5, p.muted)] {
        let mut job = egui::text::LayoutJob::simple(
            text,
            egui::FontId::proportional(font_size),
            color,
            text_rect.width(),
        );
        job.wrap.max_rows = 1;
        job.wrap.break_anywhere = true;
        painter.galley(
            rect.min + egui::vec2(44., y),
            painter.layout_job(job),
            color,
        );
    }
    response.on_hover_text(path.display().to_string())
}
