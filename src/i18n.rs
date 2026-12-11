use serde::{Deserialize, Serialize};
use std::sync::atomic::{AtomicU8, Ordering};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum Language {
    En = 0,
    PtBr = 1,
}

impl Language {
    pub fn display_name(self) -> &'static str {
        match self {
            Language::En => "English",
            Language::PtBr => "Português (Brasil)",
        }
    }

    fn from_u8(v: u8) -> Self {
        match v {
            1 => Language::PtBr,
            _ => Language::En,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum LanguagePreference {
    /// Automatically detect the OS language (defaults to English unless OS is Portuguese).
    #[default]
    Auto,
    /// Force English regardless of OS language.
    En,
    /// Force Brazilian Portuguese regardless of OS language.
    PtBr,
}

impl LanguagePreference {
    pub fn all() -> [LanguagePreference; 3] {
        [
            LanguagePreference::Auto,
            LanguagePreference::En,
            LanguagePreference::PtBr,
        ]
    }

    pub fn label(self) -> &'static str {
        match self {
            LanguagePreference::Auto => tr("Auto (System)", "Automático (Sistema)"),
            LanguagePreference::En => "English",
            LanguagePreference::PtBr => "Português (Brasil)",
        }
    }

    /// Resolves the effective runtime language. When `Auto`, detects from the OS;
    /// otherwise ignores the OS and uses the explicitly chosen language.
    pub fn resolve(self) -> Language {
        match self {
            LanguagePreference::Auto => detect_system_language(),
            LanguagePreference::En => Language::En,
            LanguagePreference::PtBr => Language::PtBr,
        }
    }
}

static ACTIVE_LANG: AtomicU8 = AtomicU8::new(Language::En as u8);

pub fn set_active_language(lang: Language) {
    ACTIVE_LANG.store(lang as u8, Ordering::Relaxed);
}

pub fn active_language() -> Language {
    Language::from_u8(ACTIVE_LANG.load(Ordering::Relaxed))
}

#[inline]
pub fn is_pt() -> bool {
    active_language() == Language::PtBr
}

/// Returns `pt_br` when active language is Brazilian Portuguese, otherwise `en` (default).
#[inline]
pub fn tr(en: &'static str, pt_br: &'static str) -> &'static str {
    if is_pt() { pt_br } else { en }
}

/// Parses a POSIX/BCP-47 locale tag (e.g. `"pt_BR.UTF-8"`, `"pt-BR"`, `"en_US.UTF-8"`, `"C"`).
pub fn parse_locale_tag(tag: &str) -> Option<Language> {
    let first = tag.split(':').next().unwrap_or("").trim();
    if first.is_empty() {
        return None;
    }
    let lower = first.to_ascii_lowercase();
    if lower == "c" || lower == "posix" || lower.starts_with("c.") {
        return Some(Language::En);
    }
    if lower == "pt" || lower.starts_with("pt_") || lower.starts_with("pt-") {
        Some(Language::PtBr)
    } else {
        Some(Language::En)
    }
}

/// Detects the operating system language. Defaults to `Language::En` unless the OS is Portuguese.
pub fn detect_system_language() -> Language {
    // Check standard POSIX locale environment variables in precedence order
    for key in ["LC_ALL", "LC_MESSAGES", "LANG", "LANGUAGE"] {
        if let Ok(val) = std::env::var(key) {
            if let Some(lang) = parse_locale_tag(&val) {
                return lang;
            }
        }
    }

    #[cfg(target_os = "windows")]
    {
        if let Some(tag) = detect_windows_locale() {
            if let Some(lang) = parse_locale_tag(&tag) {
                return lang;
            }
        }
    }

    Language::En
}

#[cfg(target_os = "windows")]
fn detect_windows_locale() -> Option<String> {
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetUserDefaultLocaleName(lp_locale_name: *mut u16, cch_locale_name: i32) -> i32;
    }
    let mut buf = [0u16; 85];
    let len = unsafe { GetUserDefaultLocaleName(buf.as_mut_ptr(), buf.len() as i32) };
    if len > 1 {
        Some(String::from_utf16_lossy(&buf[..(len as usize - 1)]))
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_locale_tag_detects_portuguese_and_defaults_to_english() {
        assert_eq!(parse_locale_tag("pt_BR.UTF-8"), Some(Language::PtBr));
        assert_eq!(parse_locale_tag("pt-BR"), Some(Language::PtBr));
        assert_eq!(parse_locale_tag("pt_PT.UTF-8"), Some(Language::PtBr));
        assert_eq!(parse_locale_tag("pt:en"), Some(Language::PtBr));
        assert_eq!(parse_locale_tag("en_US.UTF-8"), Some(Language::En));
        assert_eq!(parse_locale_tag("es_ES.UTF-8"), Some(Language::En));
        assert_eq!(parse_locale_tag("C.UTF-8"), Some(Language::En));
        assert_eq!(parse_locale_tag(""), None);
    }

    #[test]
    fn explicit_preference_overrides_os_locale() {
        assert_eq!(LanguagePreference::En.resolve(), Language::En);
        assert_eq!(LanguagePreference::PtBr.resolve(), Language::PtBr);
    }
}
