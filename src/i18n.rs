use std::sync::atomic::{AtomicU8, Ordering};

/// UI language. Stored in `ui-state.json` as `locale: "zh" | "en"`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Locale {
    Zh,
    En,
}

impl Default for Locale {
    fn default() -> Self {
        Self::system_default()
    }
}

impl Locale {
    pub const ALL: [Locale; 2] = [Locale::Zh, Locale::En];

    pub fn from_code(code: &str) -> Self {
        Self::from_locale_tag(Some(code))
    }

    /// Maps an OS locale tag to the two supported UI languages. Only `zh*`
    /// maps to Chinese and `en*` to English; unsupported or missing tags use
    /// English by product decision.
    pub fn from_locale_tag(tag: Option<&str>) -> Self {
        let Some(tag) = tag.map(str::trim).filter(|tag| !tag.is_empty()) else {
            return Self::En;
        };
        let normalized = tag.replace('_', "-").to_ascii_lowercase();
        let primary = normalized.split('-').next().unwrap_or("");
        match primary {
            "zh" => Self::Zh,
            "en" => Self::En,
            _ => Self::En,
        }
    }

    pub fn system_default() -> Self {
        Self::from_locale_tag(sys_locale::get_locale().as_deref())
    }

    pub fn code(self) -> &'static str {
        match self {
            Self::Zh => "zh",
            Self::En => "en",
        }
    }

    pub fn native_name(self) -> &'static str {
        match self {
            Self::Zh => "中文",
            Self::En => "English",
        }
    }
}

static LOCALE: AtomicU8 = AtomicU8::new(1);

pub fn set_locale(locale: Locale) {
    LOCALE.store(
        match locale {
            Locale::Zh => 0,
            Locale::En => 1,
        },
        Ordering::Relaxed,
    );
}

pub fn locale() -> Locale {
    match LOCALE.load(Ordering::Relaxed) {
        1 => Locale::En,
        _ => Locale::Zh,
    }
}

pub fn is_english() -> bool {
    locale() == Locale::En
}

/// Translates a Chinese UI string through a module-local English table.
/// Missing entries gracefully fall back to the Chinese source text.
pub fn tr(
    table: &'static [(&'static str, &'static str)],
    zh: &'static str,
) -> &'static str {
    if !is_english() {
        return zh;
    }
    lookup(table, zh).unwrap_or(zh)
}

/// Finds an English translation for a runtime-provided Chinese string.
pub fn lookup(
    table: &'static [(&'static str, &'static str)],
    zh: &str,
) -> Option<&'static str> {
    if !is_english() {
        return None;
    }
    table
        .iter()
        .find_map(|(source, translated)| (*source == zh).then_some(*translated))
}

/// Translates a `{}`-placeholder template and interpolates display arguments.
pub fn format(
    table: &'static [(&'static str, &'static str)],
    zh: &'static str,
    args: &[&dyn std::fmt::Display],
) -> String {
    let template = tr(table, zh);
    let mut output = String::with_capacity(template.len() + 16);
    let mut rest = template;
    let mut index = 0;
    while let Some(pos) = rest.find("{}") {
        output.push_str(&rest[..pos]);
        if let Some(arg) = args.get(index) {
            use std::fmt::Write as _;
            let _ = write!(output, "{arg}");
        } else {
            output.push_str("{}");
        }
        rest = &rest[pos + 2..];
        index += 1;
    }
    output.push_str(rest);
    output
}

#[cfg(test)]
mod tests {
    use super::Locale;

    #[test]
    fn maps_chinese_and_english_locale_tags() {
        assert_eq!(Locale::from_locale_tag(Some("zh-CN")), Locale::Zh);
        assert_eq!(Locale::from_locale_tag(Some("zh_TW")), Locale::Zh);
        assert_eq!(Locale::from_locale_tag(Some("zh-Hans-CN")), Locale::Zh);
        assert_eq!(Locale::from_locale_tag(Some("en-US")), Locale::En);
        assert_eq!(Locale::from_locale_tag(Some("EN_gb")), Locale::En);
    }

    #[test]
    fn unsupported_or_missing_locale_falls_back_to_english() {
        assert_eq!(Locale::from_locale_tag(Some("ja-JP")), Locale::En);
        assert_eq!(Locale::from_locale_tag(Some("fr")), Locale::En);
        assert_eq!(Locale::from_locale_tag(Some("")), Locale::En);
        assert_eq!(Locale::from_locale_tag(None), Locale::En);
    }

    #[test]
    fn persisted_locale_codes_do_not_accept_unsupported_languages() {
        assert_eq!(Locale::from_code("zh"), Locale::Zh);
        assert_eq!(Locale::from_code("en"), Locale::En);
        assert_eq!(Locale::from_code("ja"), Locale::En);
    }
}

