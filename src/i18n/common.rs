//! Shared by the GUI and the two small setup launchers.
use super::{MESSAGES, TAGS};
use std::sync::OnceLock;

pub(super) fn lookup(key: &'static str, column: usize) -> &'static str {
    if column == 0 {
        return key;
    }
    MESSAGES
        .binary_search_by_key(&key, |row| row[0])
        .map(|i| MESSAGES[i][column])
        .unwrap_or(key)
}

// Prefer an exact variant before falling back to the base language.
// Unsupported systems retain the product's default Simplified Chinese.
pub(super) fn resolve(locale: &str) -> usize {
    let locale = locale
        .split(['.', '@'])
        .next()
        .unwrap_or_default()
        .trim()
        .replace('_', "-");
    let base = locale.split('-').next().unwrap_or_default();
    TAGS.iter()
        .position(|tag| tag.eq_ignore_ascii_case(&locale))
        .or_else(|| {
            TAGS.iter().position(|tag| {
                tag.split('-')
                    .next()
                    .is_some_and(|s| s.eq_ignore_ascii_case(base))
            })
        })
        .unwrap_or(0)
}

pub(super) fn preferred() -> usize {
    static SYSTEM: OnceLock<usize> = OnceLock::new();
    *SYSTEM.get_or_init(|| {
        #[cfg(all(feature = "qa", debug_assertions))]
        if let Ok(tag) = std::env::var("LEAFNOTE_QA_LOCALE") {
            return resolve(&tag);
        }
        resolve(&os_language())
    })
}

#[cfg(windows)]
fn os_language() -> String {
    use windows_sys::Win32::Globalization::{
        GetUserDefaultUILanguage, LCIDToLocaleName, LOCALE_ALLOW_NEUTRAL_NAMES,
    };
    // Ask for the UI language, not the user's regional number/date format.
    let mut name = [0u16; 85]; // LOCALE_NAME_MAX_LENGTH includes the NUL.
    let len = unsafe {
        LCIDToLocaleName(
            u32::from(GetUserDefaultUILanguage()),
            name.as_mut_ptr(),
            name.len() as i32,
            LOCALE_ALLOW_NEUTRAL_NAMES,
        )
    };
    String::from_utf16_lossy(&name[..(len as usize).saturating_sub(1)])
}

#[cfg(target_os = "macos")]
fn os_language() -> String {
    use objc2_foundation::NSLocale;
    objc2::rc::autoreleasepool(|_| {
        NSLocale::preferredLanguages()
            .firstObject()
            .map(|s| s.to_string())
            .unwrap_or_default()
    })
}

#[cfg(not(any(windows, target_os = "macos")))]
fn os_language() -> String {
    ["LC_ALL", "LC_MESSAGES", "LANG"]
        .iter()
        .find_map(|key| std::env::var(key).ok().filter(|s| !s.is_empty()))
        .unwrap_or_default()
}
