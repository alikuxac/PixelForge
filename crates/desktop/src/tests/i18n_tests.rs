use super::*;

fn open_language_menu(
    app: &mut PixelForgeApp,
    ctx: &egui::Context,
    size: [f32; 2],
) -> egui::FullOutput {
    let output = frame(app, ctx, size, vec![]);
    click(
        app,
        ctx,
        size,
        bounds(&output, i18n::tr("menu.view")).center(),
    );
    let output = frame(app, ctx, size, vec![]);
    click(
        app,
        ctx,
        size,
        bounds(&output, i18n::tr("menu.language")).center(),
    );
    frame(app, ctx, size, vec![])
}

#[test]
fn every_language_has_a_name_code_and_translates_the_menu() {
    let keys = [
        "menu.file",
        "menu.edit",
        "menu.image",
        "menu.export",
        "menu.view",
        "menu.help",
        "menu.language",
        "menu.save",
        "menu.cut",
        "menu.copy",
        "menu.paste",
        "view.layers",
        "view.panels",
        "view.guides",
        "view.reference",
        "tool.pencil",
        "blend.multiply",
        "welcome.new",
        "welcome.start",
        "welcome.new_hint",
        "welcome.open_hint",
        "welcome.recent_hint",
        "canvas.subtitle",
        "canvas.presets",
        "canvas.width",
        "canvas.height",
        "canvas.swap",
        "canvas.limit",
        "canvas.preview",
        "canvas.transparent",
        "action.cancel",
        "theme.appearance",
        "theme.system",
        "theme.light",
        "theme.dark",
        "theme.switch_light",
        "theme.switch_dark",
    ];
    for language in i18n::Language::ALL {
        assert!(!language.name().is_empty());
        let translator = i18n::Translator::new(language);
        for key in keys {
            let text = translator.t(key);
            assert!(!text.is_empty(), "{language:?} {key}");
            assert_ne!(text, key, "{language:?} left {key} untranslated");
        }
    }
    assert_ne!(
        i18n::Translator::new(i18n::Language::English).t("menu.file"),
        i18n::Translator::new(i18n::Language::Vietnamese).t("menu.file")
    );
}

#[test]
fn language_menu_switches_the_ui_and_restores_english() {
    let ctx = egui::Context::default();
    panels::theme(&ctx);
    i18n::init_global(i18n::Language::English);
    let mut app = PixelForgeApp::new([8, 8]);
    frame(&mut app, &ctx, [1160., 780.], vec![]);
    let output = open_language_menu(&mut app, &ctx, [1160., 780.]);
    let vietnamese = bounds(&output, "Tiếng Việt").center();
    click(&mut app, &ctx, [1160., 780.], vietnamese);
    assert_eq!(i18n::language(), i18n::Language::Vietnamese);
    let output = frame(&mut app, &ctx, [1160., 780.], vec![]);
    bounds(&output, "Tệp");
    i18n::init_global(i18n::Language::English);
}

#[test]
fn language_menu_is_reachable_through_view_at_every_window_size() {
    let ctx = egui::Context::default();
    panels::theme(&ctx);
    i18n::init_global(i18n::Language::English);
    let mut app = PixelForgeApp::new([8, 8]);
    for size in [[1160., 780.], [820., 560.]] {
        for _ in 0..3 {
            frame(&mut app, &ctx, size, vec![]);
        }
        let output = open_language_menu(&mut app, &ctx, size);
        let screen = Rect::from_min_size(Pos2::ZERO, size.into());
        for language in i18n::Language::ALL {
            let entry = bounds(&output, language.name());
            assert!(
                screen.contains_rect(entry),
                "{language:?} at {entry:?} is clipped at {size:?}"
            );
        }
        frame(
            &mut app,
            &ctx,
            size,
            vec![key(Key::Escape, Modifiers::NONE)],
        );
        frame(
            &mut app,
            &ctx,
            size,
            vec![key(Key::Escape, Modifiers::NONE)],
        );
    }
}

#[test]
fn cjk_font_loads_and_renders_chinese_text() {
    let ctx = egui::Context::default();
    panels::theme(&ctx);
    let mut app = PixelForgeApp::new([8, 8]);
    frame(&mut app, &ctx, [1160., 780.], vec![]);
    fonts::apply(&ctx, i18n::Language::SimplifiedChinese);
    frame(&mut app, &ctx, [1160., 780.], vec![]);
    let galley = ctx.fonts_mut(|f| {
        f.layout_no_wrap(
            "文件 编辑 视图".to_owned(),
            egui::FontId::proportional(14.0),
            egui::Color32::WHITE,
        )
    });
    assert!(
        galley.size().x > 20.0,
        "no glyphs laid out: {:?}",
        galley.size()
    );
    assert!(
        !galley
            .rows
            .iter()
            .flat_map(|r| r.glyphs.iter())
            .any(|g| g.chr == '\u{FFFD}'),
        "replacement glyphs present"
    );
}

#[test]
fn vietnamese_text_has_every_glyph() {
    let ctx = egui::Context::default();
    panels::theme(&ctx);
    let mut app = PixelForgeApp::new([8, 8]);
    frame(&mut app, &ctx, [1160., 780.], vec![]);
    fonts::apply(&ctx, i18n::Language::Vietnamese);
    frame(&mut app, &ctx, [1160., 780.], vec![]);
    let sample = "aăâbcdđeêghiklmnoôơpqrstuưvxy\
                  AĂÂBCDĐEÊGHIKLMNOÔƠPQRSTUƯVXY\
                  áàảãạắằẳẵặấầẩẫậéèẻẽẹếềểễệíìỉĩịóòỏõọốồổỗộớờởỡợúùủũụứừửữựýỳỷỹỵ\
                  ÁÀẢÃẠẮẰẲẴẶẤẦẨẪẬÉÈẺẼẸẾỀỂỄỆÍÌỈĨỊÓÒỎÕỌỐỒỔỖỘỚỜỞỠỢÚÙỦŨỤỨỪỬỮỰÝỲỶỸỴ";
    let proportional = egui::FontId::proportional(14.0);
    let monospace = egui::FontId::monospace(12.0);
    let missing: Vec<char> = ctx.fonts_mut(|f| {
        sample
            .chars()
            .filter(|c| !f.has_glyph(&proportional, *c) || !f.has_glyph(&monospace, *c))
            .collect()
    });
    assert!(missing.is_empty(), "missing glyphs: {missing:?}");
}

#[test]
fn vietnamese_uses_one_system_face_as_primary() {
    let ctx = egui::Context::default();
    panels::theme(&ctx);
    let mut app = PixelForgeApp::new([8, 8]);
    frame(&mut app, &ctx, [1160., 780.], vec![]);
    fonts::apply(&ctx, i18n::Language::Vietnamese);
    frame(&mut app, &ctx, [1160., 780.], vec![]);
    let families = ctx.fonts_mut(|f| f.definitions().families.clone());
    for family in [egui::FontFamily::Proportional, egui::FontFamily::Monospace] {
        let list = families
            .get(&family)
            .unwrap_or_else(|| panic!("missing family {family:?}"));
        assert!(
            list.first()
                .is_some_and(|name| name.starts_with("vietnamese")),
            "{family:?} does not start with the Vietnamese face: {list:?}"
        );
    }
}

#[test]
fn every_language_name_renders_before_any_cjk_language_is_selected() {
    let ctx = egui::Context::default();
    panels::theme(&ctx);
    let mut app = PixelForgeApp::new([8, 8]);
    frame(&mut app, &ctx, [1160., 780.], vec![]);
    fonts::apply(&ctx, i18n::Language::English);
    frame(&mut app, &ctx, [1160., 780.], vec![]);
    let proportional = egui::FontId::proportional(14.0);
    let monospace = egui::FontId::monospace(12.0);
    for language in i18n::Language::ALL {
        let name = language.name();
        let missing: Vec<char> = ctx.fonts_mut(|f| {
            name.chars()
                .filter(|c| !f.has_glyph(&proportional, *c) || !f.has_glyph(&monospace, *c))
                .collect()
        });
        assert!(
            missing.is_empty(),
            "{language:?} name {name:?} has missing glyphs: {missing:?}"
        );
    }
}

#[test]
fn default_language_is_english_and_switching_does_not_persist() {
    assert_eq!(i18n::Language::default(), i18n::Language::English);
    let ctx = egui::Context::default();
    panels::theme(&ctx);
    i18n::init_global(i18n::Language::English);
    assert_eq!(i18n::language(), i18n::Language::English);
    let mut app = PixelForgeApp::new([8, 8]);
    frame(&mut app, &ctx, [1160., 780.], vec![]);
    let output = open_language_menu(&mut app, &ctx, [1160., 780.]);
    let vietnamese = bounds(&output, "Tiếng Việt").center();
    click(&mut app, &ctx, [1160., 780.], vietnamese);
    assert_eq!(i18n::language(), i18n::Language::Vietnamese);
    let preference = crate::recovery::directory()
        .expect("app data folder")
        .parent()
        .expect("parent")
        .join("language");
    let on_disk = std::fs::read_to_string(&preference).ok();
    assert!(
        on_disk.as_deref() != Some("vi"),
        "switching must not write the choice to {}",
        preference.display()
    );
    i18n::init_global(i18n::Language::English);
}
