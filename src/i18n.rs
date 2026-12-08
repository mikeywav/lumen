//! Translations. Strings live in i18n/<lang>.txt as "key = text".
//! Missing strings fall back to English.

use std::collections::HashMap;
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::OnceLock;

pub struct Lang {
    pub code: &'static str,
    /// Native name of the language
    pub native: &'static str,
    /// Which font the UI has to load for it
    pub script: Script,
    data: &'static str,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Script {
    Latin,
    Japanese,
    ChineseSimplified,
    ChineseTraditional,
    Korean,
}

macro_rules! lang {
    ($code:literal, $native:literal, $script:ident) => {
        Lang {
            code: $code,
            native: $native,
            script: Script::$script,
            data: include_str!(concat!("../i18n/", $code, ".txt")),
        }
    };
}

pub const LANGS: &[Lang] = &[
    lang!("de", "Deutsch", Latin),
    lang!("en", "English", Latin),
    lang!("ja", "日本語", Japanese),
    lang!("zh-CN", "简体中文", ChineseSimplified),
    lang!("zh-TW", "繁體中文", ChineseTraditional),
    lang!("ko", "한국어", Korean),
    lang!("ru", "Русский", Latin),
    lang!("uk", "Українська", Latin),
    lang!("tr", "Türkçe", Latin),
    lang!("es", "Español", Latin),
    lang!("fr", "Français", Latin),
    lang!("it", "Italiano", Latin),
    lang!("pt-BR", "Português (Brasil)", Latin),
    lang!("pl", "Polski", Latin),
    lang!("nl", "Nederlands", Latin),
    lang!("vi", "Tiếng Việt", Latin),
];

const EN: usize = 1;
static CURRENT: AtomicUsize = AtomicUsize::new(EN);
static TABLES: OnceLock<Vec<HashMap<&'static str, &'static str>>> = OnceLock::new();

fn parse(data: &'static str) -> HashMap<&'static str, &'static str> {
    data.lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .filter_map(|l| l.split_once('='))
        .map(|(k, v)| (k.trim(), v.trim()))
        .collect()
}

fn tables() -> &'static Vec<HashMap<&'static str, &'static str>> {
    TABLES.get_or_init(|| LANGS.iter().map(|l| parse(l.data)).collect())
}

/// Text for a key in the current language.
pub fn t(key: &str) -> &'static str {
    let tabs = tables();
    let cur = CURRENT.load(Ordering::Relaxed);
    tabs[cur]
        .get(key)
        .or_else(|| tabs[EN].get(key))
        .copied()
        .unwrap_or_else(|| {
            // Unknown key: show the key itself so it's obvious while testing
            Box::leak(key.to_string().into_boxed_str())
        })
}

/// Text with one "{}" placeholder.
pub fn tf(key: &str, arg: impl std::fmt::Display) -> String {
    t(key).replacen("{}", &arg.to_string(), 1)
}

pub fn current() -> &'static Lang {
    &LANGS[CURRENT.load(Ordering::Relaxed)]
}

/// Sets the language ("auto" = system language). Unknown codes fall back to English.
pub fn set(code: &str) {
    let code = if code.eq_ignore_ascii_case("auto") || code.is_empty() {
        system_language()
    } else {
        code.to_string()
    };
    CURRENT.store(find(&code), Ordering::Relaxed);
}

fn find(code: &str) -> usize {
    let code = code.to_lowercase();
    // Exact match first, then language only ("de-AT" -> "de", "zh-HK" -> "zh-TW")
    if let Some(i) = LANGS.iter().position(|l| l.code.to_lowercase() == code) {
        return i;
    }
    if code.starts_with("zh") {
        let traditional = ["tw", "hk", "mo", "hant"].iter().any(|r| code.contains(r));
        return if traditional { 4 } else { 3 };
    }
    let base = code.split(['-', '_']).next().unwrap_or("");
    LANGS
        .iter()
        .position(|l| l.code.split('-').next() == Some(base))
        .unwrap_or(EN)
}

/// Windows display language, e.g. "de-DE".
pub fn system_language() -> String {
    #[cfg(windows)]
    unsafe {
        use windows::Win32::Globalization::GetUserDefaultLocaleName;
        let mut buf = [0u16; 85];
        let n = GetUserDefaultLocaleName(&mut buf);
        if n > 1 {
            return String::from_utf16_lossy(&buf[..(n as usize - 1)]);
        }
    }
    std::env::var("LANG")
        .unwrap_or_else(|_| "en".into())
        .replace('_', "-")
}

/// Reads `language` from lumen.toml and applies it.
pub fn init_from_config(path: &Path) {
    let lang = crate::config::load(path)
        .map(|c| c.language)
        .unwrap_or_else(|_| "auto".into());
    set(&lang);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_languages_complete() {
        let tabs = tables();
        let en = &tabs[EN];
        for (i, l) in LANGS.iter().enumerate() {
            for k in en.keys() {
                assert!(tabs[i].contains_key(k), "{}: fehlt {k}", l.code);
                if en[k].contains("{}") {
                    assert!(
                        tabs[i][k].contains("{}"),
                        "{}: Platzhalter fehlt in {k}",
                        l.code
                    );
                }
            }
        }
    }

    #[test]
    fn language_matching() {
        assert_eq!(LANGS[find("de-AT")].code, "de");
        assert_eq!(LANGS[find("zh-HK")].code, "zh-TW");
        assert_eq!(LANGS[find("zh-Hans-CN")].code, "zh-CN");
        assert_eq!(LANGS[find("pt-PT")].code, "pt-BR");
        assert_eq!(LANGS[find("xx")].code, "en");
    }

    #[test]
    fn lookup_and_placeholder() {
        CURRENT.store(find("de"), Ordering::Relaxed);
        assert_eq!(t("tray.quit"), "lumen beenden");
        assert_eq!(tf("dev.leds", 120), "120 LEDs");
        CURRENT.store(EN, Ordering::Relaxed);
    }
}
