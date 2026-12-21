//! Font selection for scripts the bundled fonts do not cover.
//!
//! egui ships Ubuntu-Light and Hack, which cover Latin and Cyrillic but miss
//! 44 of the 74 Vietnamese characters (the stacked-diacritic forms such as
//! `ệ`, `ộ`, `ữ`, `ợ`) and all of Chinese, Japanese and Korean. Missing glyphs
//! render as a replacement box.
//!
//! Nothing is bundled: fonts come from the OS. A missing system font simply
//! leaves the default chain in place.
use crate::i18n::Language;
use eframe::egui::{Context, FontData, FontDefinitions, FontFamily};
use std::{
    path::PathBuf,
    sync::{Arc, OnceLock},
};

/// Proportional fonts with full Vietnamese coverage, in preference order.
fn vietnamese() -> &'static [&'static str] {
    &[
        "C:/Windows/Fonts/segoeui.ttf",
        "C:/Windows/Fonts/arial.ttf",
        "C:/Windows/Fonts/tahoma.ttf",
        "C:/Windows/Fonts/verdana.ttf",
        "C:/Windows/Fonts/calibri.ttf",
        "/System/Library/Fonts/SFNS.ttf",
        "/System/Library/Fonts/Helvetica.ttc",
        "/Library/Fonts/Arial.ttf",
        "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
        "/usr/share/fonts/truetype/noto/NotoSans-Regular.ttf",
        "/usr/share/fonts/truetype/liberation/LiberationSans-Regular.ttf",
    ]
}

/// Monospace fonts with full Vietnamese coverage, in preference order.
fn vietnamese_mono() -> &'static [&'static str] {
    &[
        "C:/Windows/Fonts/consola.ttf",
        "C:/Windows/Fonts/cour.ttf",
        "/System/Library/Fonts/Menlo.ttc",
        "/usr/share/fonts/truetype/dejavu/DejaVuSansMono.ttf",
        "/usr/share/fonts/truetype/liberation/LiberationMono-Regular.ttf",
    ]
}

/// System font candidates for one CJK script, in preference order.
///
/// No single system font covers all three scripts: Microsoft YaHei has no
/// Hangul, Yu Gothic has no simplified Hanzi, and Malgun Gothic has neither.
/// All three are installed as fallbacks so every language name in the picker
/// renders whatever language the UI is currently in.
fn cjk(language: Language) -> &'static [&'static str] {
    match language {
        Language::SimplifiedChinese => &[
            "C:/Windows/Fonts/msyh.ttc",
            "C:/Windows/Fonts/simhei.ttf",
            "C:/Windows/Fonts/simsun.ttc",
            "/System/Library/Fonts/PingFang.ttc",
            "/System/Library/Fonts/STHeiti Light.ttc",
            "/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc",
            "/usr/share/fonts/truetype/wqy/wqy-microhei.ttc",
        ],
        Language::Japanese => &[
            "C:/Windows/Fonts/YuGothM.ttc",
            "C:/Windows/Fonts/msgothic.ttc",
            "C:/Windows/Fonts/meiryo.ttc",
            "/System/Library/Fonts/ヒラギノ角ゴシック W3.ttc",
            "/System/Library/Fonts/Hiragino Sans GB.ttc",
            "/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc",
        ],
        Language::Korean => &[
            "C:/Windows/Fonts/malgun.ttf",
            "C:/Windows/Fonts/gulim.ttc",
            "/System/Library/Fonts/AppleSDGothicNeo.ttc",
            "/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc",
        ],
        _ => &[],
    }
}

/// Read the first candidate that exists on disk.
fn load(candidates: &[&str]) -> Option<Vec<u8>> {
    candidates
        .iter()
        .map(PathBuf::from)
        .find(|path| path.is_file())
        .and_then(|path| std::fs::read(path).ok())
}

/// Font bytes are read once and reused across language switches: the CJK
/// files are large and re-reading them on every switch would stall the UI.
fn cached(slot: &'static OnceLock<Option<Vec<u8>>>, candidates: &[&str]) -> Option<&'static [u8]> {
    slot.get_or_init(|| load(candidates)).as_deref()
}

static VIETNAMESE: OnceLock<Option<Vec<u8>>> = OnceLock::new();
static VIETNAMESE_MONO: OnceLock<Option<Vec<u8>>> = OnceLock::new();
static CJK_ZH: OnceLock<Option<Vec<u8>>> = OnceLock::new();
static CJK_JA: OnceLock<Option<Vec<u8>>> = OnceLock::new();
static CJK_KO: OnceLock<Option<Vec<u8>>> = OnceLock::new();

fn add(
    defs: &mut FontDefinitions,
    name: &str,
    bytes: &[u8],
    families: &[FontFamily],
    primary: bool,
) {
    defs.font_data.insert(
        name.to_owned(),
        Arc::new(FontData::from_owned(bytes.to_vec())),
    );
    for family in families {
        let list = defs.families.entry(family.clone()).or_default();
        if primary {
            list.insert(0, name.to_owned());
        } else {
            list.push(name.to_owned());
        }
    }
}

/// Build the font set for `language` and install it on `ctx`.
///
/// For Vietnamese the system font becomes the primary face, so every glyph in
/// a word comes from one typeface instead of mixing Ubuntu-Light accents with
/// a fallback's. For other languages it is only a last-resort fallback, since
/// Vietnamese can still appear in layer and file names. All three CJK fonts
/// are always installed as fallbacks, so the language picker shows every
/// language name correctly before any CJK language is selected.
///
/// Called at startup and when the language changes, never per frame.
pub fn apply(ctx: &Context, language: Language) {
    let mut defs = FontDefinitions::default();
    let vietnamese_ui = language == Language::Vietnamese;
    if let Some(bytes) = cached(&VIETNAMESE, vietnamese()) {
        add(
            &mut defs,
            "vietnamese",
            bytes,
            &[FontFamily::Proportional],
            vietnamese_ui,
        );
    }
    if let Some(bytes) = cached(&VIETNAMESE_MONO, vietnamese_mono()) {
        add(
            &mut defs,
            "vietnamese-mono",
            bytes,
            &[FontFamily::Monospace],
            vietnamese_ui,
        );
    }
    for (slot, code, script) in [
        (&CJK_ZH, "zh", Language::SimplifiedChinese),
        (&CJK_JA, "ja", Language::Japanese),
        (&CJK_KO, "ko", Language::Korean),
    ] {
        if let Some(bytes) = cached(slot, cjk(script)) {
            add(
                &mut defs,
                &format!("cjk-{code}"),
                bytes,
                &[FontFamily::Proportional, FontFamily::Monospace],
                false,
            );
        }
    }
    ctx.set_fonts(defs);
}
