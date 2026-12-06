//! Locale for Herdr's own terminal interface. Commands, IDs, and PTY contents are not translated.
#[cfg(not(test))]
use std::sync::atomic::{AtomicBool, Ordering};

#[cfg(not(test))]
static ZH: AtomicBool = AtomicBool::new(false);

#[cfg(test)]
thread_local! {
    // Unit tests build multiple shells in parallel and must not share a locale.
    static ZH: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

pub(crate) fn is_zh() -> bool {
    #[cfg(not(test))]
    return ZH.load(Ordering::Relaxed);
    #[cfg(test)]
    return ZH.get();
}

pub(crate) fn set_language(code: &str) {
    let zh = code == "zh-CN";
    #[cfg(not(test))]
    ZH.store(zh, Ordering::Relaxed);
    #[cfg(test)]
    ZH.set(zh);
}

pub(crate) fn language() -> &'static str {
    if is_zh() {
        "zh-CN"
    } else {
        "en"
    }
}

pub(crate) fn tr(en: &'static str, zh: &'static str) -> &'static str {
    if is_zh() {
        zh
    } else {
        en
    }
}

fn saved_language(config: &str) -> Option<&'static str> {
    #[derive(serde::Deserialize)]
    struct Preference {
        language: String,
    }
    match serde_json::from_str::<Preference>(config)
        .ok()?
        .language
        .as_str()
    {
        "zh-CN" => Some("zh-CN"),
        "en" => Some("en"),
        _ => None,
    }
}

pub(crate) fn initialize() {
    // Start-Herdr-ACP.cmd sets the same preferences file for Herdr and its ACP pane.
    // Do not spawn Node or scan for adapters just to render the first frame.
    if let Some(path) = std::env::var_os("HERDR_UI_LOCALE_FILE") {
        let code = std::fs::read_to_string(path)
            .ok()
            .as_deref()
            .and_then(saved_language)
            .unwrap_or("zh-CN");
        set_language(code);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preferences_decode_only_supported_locales() {
        assert_eq!(
            saved_language(r#"{"language":"zh-CN","adapter":"doubao"}"#),
            Some("zh-CN")
        );
        assert_eq!(saved_language(r#"{"language":"en"}"#), Some("en"));
        assert_eq!(saved_language(r#"{"language":"xx"}"#), None);
        assert_eq!(saved_language("{}"), None);
        assert_eq!(saved_language("not JSON"), None);
    }
}
