//! Embedded translation catalogs, with system locale detection and English fallback.

use std::{collections::BTreeMap, sync::OnceLock};

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum Language {
    #[default]
    Auto,
    English,
    Russian,
}

impl Language {
    pub fn from_code(code: &str) -> Option<Self> {
        match code {
            "auto" => Some(Self::Auto),
            "en" => Some(Self::English),
            "ru" => Some(Self::Russian),
            _ => None,
        }
    }

    pub fn code(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::English => "en",
            Self::Russian => "ru",
        }
    }

    pub fn resolve(self) -> Self {
        if self == Self::Auto {
            language_for_locale(sys_locale::get_locale().as_deref().unwrap_or("en"))
        } else {
            self
        }
    }
}

pub fn language_for_locale(locale: &str) -> Language {
    if locale
        .split(['-', '_', '.', '@'])
        .next()
        .is_some_and(|value| value.eq_ignore_ascii_case("ru"))
    {
        Language::Russian
    } else {
        Language::English
    }
}

fn catalogs() -> &'static [BTreeMap<String, String>; 2] {
    static CATALOGS: OnceLock<[BTreeMap<String, String>; 2]> = OnceLock::new();
    CATALOGS.get_or_init(|| {
        [
            serde_json::from_str(include_str!("../../../i18n/en.json")).unwrap_or_default(),
            serde_json::from_str(include_str!("../../../i18n/ru.json")).unwrap_or_default(),
        ]
    })
}

pub fn text(language: Language, key: &str) -> &str {
    let index = usize::from(language.resolve() == Language::Russian);
    catalogs()
        .get(index)
        .and_then(|catalog| catalog.get(key))
        .or_else(|| catalogs().first().and_then(|catalog| catalog.get(key)))
        .map_or(key, String::as_str)
}

pub fn format(language: Language, key: &str, values: &[(&str, &str)]) -> String {
    let mut result = text(language, key).to_owned();
    for (name, value) in values {
        result = result.replace(&format!("{{{name}}}"), value);
    }
    result
}
