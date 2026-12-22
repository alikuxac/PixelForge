use eframe::egui::{self, Color32, FontId, Margin, Stroke, Ui, vec2};
use std::{fs, io, io::Write, path::PathBuf};

#[derive(Clone, Copy)]
pub(crate) struct Palette {
    pub panel: Color32,
    pub chrome: Color32,
    pub canvas: Color32,
    pub dots: Color32,
    pub surface: Color32,
    pub hover: Color32,
    pub edge: Color32,
    pub control_edge: Color32,
    pub text: Color32,
    pub muted: Color32,
    pub accent: Color32,
    pub accent_fill: Color32,
    pub secondary: Color32,
    pub secondary_fill: Color32,
    pub danger: Color32,
}

impl Palette {
    pub fn for_theme(theme: egui::Theme) -> Self {
        let rgb = Color32::from_rgb;
        match theme {
            egui::Theme::Dark => Self {
                panel: rgb(32, 35, 41),
                chrome: rgb(25, 28, 33),
                canvas: rgb(21, 23, 28),
                dots: rgb(43, 47, 55),
                surface: rgb(40, 44, 52),
                hover: rgb(53, 58, 68),
                edge: rgb(62, 68, 78),
                control_edge: rgb(116, 125, 141),
                text: rgb(233, 236, 242),
                muted: rgb(166, 176, 192),
                accent: rgb(244, 188, 113),
                accent_fill: rgb(67, 51, 34),
                secondary: rgb(113, 210, 187),
                secondary_fill: rgb(29, 62, 56),
                danger: rgb(255, 146, 155),
            },
            egui::Theme::Light => Self {
                panel: rgb(248, 249, 251),
                chrome: rgb(237, 240, 244),
                canvas: rgb(223, 228, 235),
                dots: rgb(192, 200, 211),
                surface: Color32::WHITE,
                hover: rgb(228, 233, 240),
                edge: rgb(202, 209, 219),
                control_edge: rgb(126, 137, 153),
                text: rgb(32, 39, 51),
                muted: rgb(83, 96, 115),
                accent: rgb(139, 75, 14),
                accent_fill: rgb(251, 234, 208),
                secondary: rgb(19, 108, 88),
                secondary_fill: rgb(218, 240, 233),
                danger: rgb(177, 35, 51),
            },
        }
    }
}

pub(crate) fn palette(ui: &Ui) -> Palette {
    Palette::for_theme(if ui.visuals().dark_mode {
        egui::Theme::Dark
    } else {
        egui::Theme::Light
    })
}

pub(crate) fn configure(ctx: &egui::Context) {
    for theme in [egui::Theme::Dark, egui::Theme::Light] {
        let p = Palette::for_theme(theme);
        ctx.style_mut_of(theme, |s| {
            let v = &mut s.visuals;
            v.panel_fill = p.panel;
            v.window_fill = p.panel;
            v.window_stroke = Stroke::new(1., p.edge);
            v.window_corner_radius = 10.into();
            v.menu_corner_radius = 6.into();
            v.extreme_bg_color = p.canvas;
            v.text_edit_bg_color = Some(p.surface);
            v.faint_bg_color = p.surface;
            v.code_bg_color = p.surface;
            v.weak_text_color = Some(p.muted);
            v.selection.bg_fill = p.accent_fill;
            v.selection.stroke = Stroke::new(1., p.accent);
            v.hyperlink_color = p.secondary;
            v.warn_fg_color = p.accent;
            v.error_fg_color = p.danger;
            v.text_cursor.stroke.color = p.accent;
            v.widgets.noninteractive.bg_fill = p.panel;
            v.widgets.noninteractive.weak_bg_fill = p.panel;
            v.widgets.noninteractive.bg_stroke = Stroke::new(1., p.edge);
            v.widgets.noninteractive.fg_stroke = Stroke::new(1., p.text);
            for widget in [
                &mut v.widgets.inactive,
                &mut v.widgets.hovered,
                &mut v.widgets.active,
                &mut v.widgets.open,
            ] {
                widget.corner_radius = 5.into();
                widget.expansion = 0.;
                widget.fg_stroke = Stroke::new(1.5, p.text);
                widget.bg_stroke = Stroke::new(1., p.control_edge);
                widget.bg_fill = p.surface;
                widget.weak_bg_fill = p.surface;
            }
            v.widgets.hovered.bg_fill = p.hover;
            v.widgets.hovered.weak_bg_fill = p.hover;
            v.widgets.hovered.bg_stroke.color = p.muted;
            v.widgets.active.bg_fill = p.accent_fill;
            v.widgets.active.weak_bg_fill = p.accent_fill;
            v.widgets.active.bg_stroke.color = p.accent;
            v.widgets.active.fg_stroke.color = p.accent;
            v.widgets.open.bg_fill = p.hover;
            v.widgets.open.weak_bg_fill = p.hover;
            v.interact_cursor = Some(egui::CursorIcon::PointingHand);
            s.text_styles
                .insert(egui::TextStyle::Small, FontId::proportional(11.5));
            s.spacing.item_spacing = vec2(5., 5.);
            s.spacing.window_margin = Margin::same(14);
            s.spacing.button_padding = vec2(7., 4.);
            s.spacing.interact_size.y = 23.;
        });
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Mode {
    #[default]
    System,
    Light,
    Dark,
}

impl Mode {
    pub const ALL: [Self; 3] = [Self::System, Self::Light, Self::Dark];

    pub fn label(self) -> &'static str {
        crate::i18n::tr(match self {
            Self::System => "theme.system",
            Self::Light => "theme.light",
            Self::Dark => "theme.dark",
        })
    }

    fn key(self) -> &'static str {
        match self {
            Self::System => "system",
            Self::Light => "light",
            Self::Dark => "dark",
        }
    }

    fn parse(value: &str) -> Self {
        match value.trim() {
            "light" => Self::Light,
            "dark" => Self::Dark,
            _ => Self::System,
        }
    }
}

#[derive(Default)]
pub(crate) struct Appearance {
    pub mode: Mode,
    file: Option<PathBuf>,
}

impl crate::PixelForgeApp {
    pub(crate) fn set_appearance(&mut self, ctx: &egui::Context, mode: Mode) {
        if let Err(error) = self.appearance.choose(ctx, mode) {
            self.status = format!("Appearance changed, but could not save the preference: {error}");
        }
    }
}

impl Appearance {
    pub fn load() -> Self {
        let file = crate::recovery::directory()
            .ok()
            .and_then(|dir| dir.parent().map(|parent| parent.join("appearance")));
        Self::read(file)
    }

    fn read(file: Option<PathBuf>) -> Self {
        let mode = file
            .as_ref()
            .and_then(|path| {
                let metadata = fs::metadata(path).ok()?;
                (metadata.is_file() && metadata.len() <= 32)
                    .then(|| fs::read_to_string(path).ok())
                    .flatten()
            })
            .map(|value| Mode::parse(&value))
            .unwrap_or_default();
        Self { mode, file }
    }

    pub fn apply(&self, ctx: &egui::Context) {
        ctx.set_theme(match self.mode {
            Mode::System => egui::ThemePreference::System,
            Mode::Light => egui::ThemePreference::Light,
            Mode::Dark => egui::ThemePreference::Dark,
        });
    }

    pub fn choose(&mut self, ctx: &egui::Context, mode: Mode) -> io::Result<()> {
        self.mode = mode;
        self.apply(ctx);
        ctx.request_repaint();
        if let Some(file) = &self.file {
            let parent = file
                .parent()
                .ok_or_else(|| io::Error::other("Invalid appearance path"))?;
            fs::create_dir_all(parent)?;
            let mut temp = tempfile::NamedTempFile::new_in(parent)?;
            writeln!(temp, "{}", mode.key())?;
            temp.persist(file)?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests;
