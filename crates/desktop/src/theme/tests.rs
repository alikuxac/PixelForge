use super::*;

fn luminance(color: Color32) -> f32 {
    fn linear(channel: u8) -> f32 {
        let value = f32::from(channel) / 255.;
        if value <= 0.04045 {
            value / 12.92
        } else {
            ((value + 0.055) / 1.055).powf(2.4)
        }
    }
    0.2126 * linear(color.r()) + 0.7152 * linear(color.g()) + 0.0722 * linear(color.b())
}

fn contrast(foreground: Color32, background: Color32) -> f32 {
    let a = luminance(foreground);
    let b = luminance(background);
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

#[test]
fn both_themes_keep_text_contrasty_and_have_distinct_surfaces() {
    for theme in [egui::Theme::Dark, egui::Theme::Light] {
        let p = Palette::for_theme(theme);
        assert!(contrast(p.text, p.panel) >= 7.0);
        assert!(contrast(p.muted, p.panel) >= 4.5);
        assert!(contrast(p.accent, p.panel) >= 4.5);
        assert!(contrast(p.secondary, p.panel) >= 4.5);
        assert_ne!(p.panel, p.chrome);
        assert_ne!(p.canvas, p.panel);
        assert_ne!(p.hover, p.surface);
    }
    assert_ne!(
        Palette::for_theme(egui::Theme::Dark).panel,
        Palette::for_theme(egui::Theme::Light).panel
    );
}

#[test]
fn theme_selection_applies_saves_and_reloads() -> io::Result<()> {
    let dir = tempfile::tempdir()?;
    let file = dir.path().join("appearance");
    let ctx = egui::Context::default();
    configure(&ctx);
    let mut appearance = Appearance::read(Some(file.clone()));
    appearance.choose(&ctx, Mode::Light)?;
    assert_eq!(ctx.theme(), egui::Theme::Light);
    assert_eq!(fs::read_to_string(&file)?.trim(), "light");
    assert_eq!(Appearance::read(Some(file)).mode, Mode::Light);
    appearance.choose(&ctx, Mode::Dark)?;
    assert_eq!(ctx.theme(), egui::Theme::Dark);
    assert_eq!(appearance.mode, Mode::Dark);
    Ok(())
}
