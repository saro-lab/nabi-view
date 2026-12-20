mod catalogs;
mod language;
mod resolve;
#[cfg(test)]
mod tests;
pub use language::Language;
pub(crate) use resolve::resolve;
use std::{cell::Cell, collections::BTreeMap, sync::OnceLock};
static CATALOGS: [OnceLock<BTreeMap<String, String>>; catalogs::SOURCES.len()] =
    [const { OnceLock::new() }; catalogs::SOURCES.len()];
thread_local! { static CURRENT: Cell<usize> = const { Cell::new(0) }; }
#[cfg(any(target_os = "ios", target_os = "android", test))]
static NATIVE_CURRENT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
fn catalog(index: usize) -> &'static BTreeMap<String, String> {
    CATALOGS[index].get_or_init(|| {
        let messages: BTreeMap<String, String> =
            serde_json::from_str(catalogs::SOURCES[index]).expect("validated locale catalog");
        #[cfg(target_os = "ios")]
        let messages = {
            let mut messages = messages;
            let display_name = messages["app-name"].clone();
            let mobile_name = messages["app-name-ios"].clone();
            for (key, text) in &mut messages {
                if key != "app-name-ios" && text.contains(&display_name) {
                    *text = text.replace(&display_name, &mobile_name);
                }
            }
            messages
        };
        messages
    })
}
pub fn current() -> Language {
    Language::ALL[CURRENT.get() + 1].clone()
}
pub fn is_rtl() -> bool {
    current().is_rtl()
}
pub fn set_language(preference: Language) {
    let locale = match preference {
        Language::System => resolve(&crate::platform::locale::preferred_languages()),
        Language::Other(_) => Language::English,
        language => language,
    };
    let index = Language::ALL[1..]
        .iter()
        .position(|item| *item == locale)
        .unwrap_or(0);
    CURRENT.set(index);
    #[cfg(any(target_os = "ios", target_os = "android"))]
    NATIVE_CURRENT.store(index, std::sync::atomic::Ordering::Relaxed);
}
#[cfg(test)]
fn message_id(key: &str) -> &str {
    static ALIASES: OnceLock<BTreeMap<String, String>> = OnceLock::new();
    ALIASES
        .get_or_init(|| {
            serde_json::from_str(include_str!(concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/src/i18n/test_aliases.json"
            )))
            .expect("message aliases")
        })
        .get(key)
        .map(String::as_str)
        .unwrap_or(key)
}
pub fn tr(key: &str) -> &str {
    translate_at(CURRENT.get(), key)
}
#[cfg(any(target_os = "ios", target_os = "android", test))]
pub(crate) fn native_tr(key: &str) -> &str {
    translate_at(
        NATIVE_CURRENT.load(std::sync::atomic::Ordering::Relaxed),
        key,
    )
}
#[cfg(any(target_os = "android", test))]
pub(crate) fn native_is_rtl() -> bool {
    Language::ALL[NATIVE_CURRENT.load(std::sync::atomic::Ordering::Relaxed) + 1].is_rtl()
}
fn translate_at(index: usize, key: &str) -> &str {
    let mut key = key;
    if key == "reveal-in-file-manager" {
        if cfg!(target_os = "macos") {
            key = "show-in-finder";
        } else if cfg!(windows) {
            key = "show-in-file-explorer";
        }
    }
    catalog(index)
        .get(key)
        .filter(|s| !s.is_empty())
        .or_else(|| catalog(0).get(key))
        .map(String::as_str)
        .unwrap_or(key)
}
pub fn format(key: &str, arguments: &[(&str, &str)]) -> String {
    let message = tr(key);
    let mut result = String::with_capacity(message.len());
    let mut rest = message;
    while let Some(start) = rest.find('{') {
        result.push_str(&rest[..start]);
        let Some(end) = rest[start + 1..].find('}') else {
            result.push_str(&rest[start..]);
            return result;
        };
        let name = &rest[start + 1..start + 1 + end];
        if let Some((_, value)) = arguments.iter().find(|(key, _)| *key == name) {
            if is_rtl() && name != "label" {
                result.push('\u{2068}');
            }
            result.push_str(value);
            if is_rtl() && name != "label" {
                result.push('\u{2069}');
            }
        } else {
            result.push_str(&rest[start..start + end + 2]);
        }
        rest = &rest[start + end + 2..];
    }
    result.push_str(rest);
    result
}

pub fn value_label(label: &str, value: &str) -> String {
    format("value-label", &[("label", tr(label)), ("value", value)])
}

pub(crate) fn seconds_suffix() -> String {
    let unit = tr("seconds");
    match current() {
        Language::Korean | Language::Japanese => unit.to_owned(),
        _ => format!(" {unit}"),
    }
}

#[cfg(test)]
pub(crate) fn test_tr(key: &str) -> &str {
    tr(message_id(key))
}
