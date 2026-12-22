use std::cell::Cell;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(u8)]
pub enum Language {
    #[default]
    English = 0,
    Vietnamese = 1,
    SimplifiedChinese = 2,
    Japanese = 3,
    Korean = 4,
    Spanish = 5,
    French = 6,
    German = 7,
    Portuguese = 8,
    Russian = 9,
}

impl Language {
    pub const ALL: [Self; 10] = [
        Self::English,
        Self::Vietnamese,
        Self::SimplifiedChinese,
        Self::Japanese,
        Self::Korean,
        Self::Spanish,
        Self::French,
        Self::German,
        Self::Portuguese,
        Self::Russian,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Self::English => "English",
            Self::Vietnamese => "Tiếng Việt",
            Self::SimplifiedChinese => "简体中文",
            Self::Japanese => "日本語",
            Self::Korean => "한국어",
            Self::Spanish => "Español",
            Self::French => "Français",
            Self::German => "Deutsch",
            Self::Portuguese => "Português",
            Self::Russian => "Русский",
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct Translator {
    language: Language,
}

impl Translator {
    pub fn new(language: Language) -> Self {
        Self { language }
    }

    pub fn t(&self, key: &'static str) -> &'static str {
        for table in [
            ACTION, DIALOG, EFFECT, LABEL, MENU, MISC, PANEL, START, THEME,
        ] {
            if let Some((_, values)) = table.iter().find(|(name, _)| *name == key) {
                let value = values[self.language as usize];
                return if value.is_empty() { values[0] } else { value };
            }
        }
        match self.language {
            Language::English => en(key),
            Language::Vietnamese => vi(key),
            Language::SimplifiedChinese => zh(key),
            Language::Japanese => ja(key),
            Language::Korean => ko(key),
            Language::Spanish => es(key),
            Language::French => fr(key),
            Language::German => de(key),
            Language::Portuguese => pt(key),
            Language::Russian => ru(key),
        }
    }
}

thread_local! {
    static LANGUAGE: Cell<Language> = const { Cell::new(Language::English) };
}

pub fn set_language(language: Language) {
    LANGUAGE.with(|slot| slot.set(language));
}

pub fn language() -> Language {
    LANGUAGE.with(Cell::get)
}

pub fn init_global(language: Language) {
    set_language(language);
}

pub fn tr(key: &'static str) -> &'static str {
    Translator::new(language()).t(key)
}

mod de;
mod en;
mod es;
mod extra_action;
mod extra_dialog;
mod extra_effect;
mod extra_label;
mod extra_menu;
mod extra_misc;
mod extra_panel;
mod extra_start;
mod extra_theme;
mod fr;
mod ja;
mod ko;
mod pt;
mod ru;
mod vi;
mod zh;

use de::de;
use en::en;
use es::es;
use extra_action::ENTRIES as ACTION;
use extra_dialog::ENTRIES as DIALOG;
use extra_effect::ENTRIES as EFFECT;
use extra_label::ENTRIES as LABEL;
use extra_menu::ENTRIES as MENU;
use extra_misc::ENTRIES as MISC;
use extra_panel::ENTRIES as PANEL;
use extra_start::ENTRIES as START;
use extra_theme::ENTRIES as THEME;
use fr::fr;
use ja::ja;
use ko::ko;
use pt::pt;
use ru::ru;
use vi::vi;
use zh::zh;
