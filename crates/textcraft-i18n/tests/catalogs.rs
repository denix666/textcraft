use std::collections::{BTreeMap, BTreeSet};
use textcraft_i18n::{Language, language_for_locale, text};

fn placeholders(value: &str) -> BTreeSet<&str> {
    value
        .split('{')
        .skip(1)
        .filter_map(|piece| piece.split_once('}').map(|(key, _)| key))
        .collect()
}

#[test]
fn catalogs_have_identical_keys_and_placeholders() {
    let en: BTreeMap<String, String> =
        serde_json::from_str(include_str!("../../../i18n/en.json")).unwrap();
    let ru: BTreeMap<String, String> =
        serde_json::from_str(include_str!("../../../i18n/ru.json")).unwrap();
    assert_eq!(en.keys().collect::<Vec<_>>(), ru.keys().collect::<Vec<_>>());
    assert!(en.len() > 50);
    for (key, value) in &en {
        assert!(!value.is_empty());
        assert!(!ru[key].is_empty());
        assert_eq!(placeholders(value), placeholders(&ru[key]), "{key}");
        assert_eq!(text(Language::English, key), value);
        assert_eq!(text(Language::Russian, key), ru[key]);
    }
}

#[test]
fn locales_and_fallback_are_predictable() {
    for locale in ["ru", "ru_RU.UTF-8", "ru-BY", "RU_ru@euro"] {
        assert_eq!(language_for_locale(locale), Language::Russian);
    }
    for locale in ["en_US.UTF-8", "en-GB", "de_DE", "C", "POSIX", ""] {
        assert_eq!(language_for_locale(locale), Language::English);
    }
    assert_eq!(text(Language::English, "save"), "Save");
    assert_eq!(text(Language::Russian, "save"), "Сохранить");
    assert_eq!(text(Language::Russian, "unknown-key"), "unknown-key");
    assert_eq!(
        textcraft_i18n::format(Language::English, "confirm_body", &[("file", "note.txt")]),
        "There are unsaved changes in “note.txt”."
    );
}
