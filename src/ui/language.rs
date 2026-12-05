use super::Model;
use std::collections::HashMap;

// After "auto", the codes follow the column order in translations.txt.
pub(super) const CODES: [&str; 15] = [
    "auto", "en", "zh", "ko", "ja", "vi", "hi", "es-ES", "es-419", "it", "fr", "pt", "pl", "de",
    "da",
];
pub(super) const NAMES: [&str; CODES.len()] = [
    "Terminal",
    "English",
    "简体中文",
    "한국어",
    "日本語",
    "Tiếng Việt",
    "हिन्दी",
    "Español (España)",
    "Español (Latinoamérica)",
    "Italiano",
    "Français",
    "Português (Brasil)",
    "Polski",
    "Deutsch",
    "Dansk",
];
pub(super) const MARKS: [&str; CODES.len()] = [
    "›_", "EN", "ZH", "KO", "JA", "VI", "HI", "ES", "ES-419", "IT", "FR", "PT", "PL", "DE", "DA",
];

fn language_index(locale: &str) -> usize {
    let tag = locale
        .split(['.', '@'])
        .next()
        .unwrap_or("")
        .to_ascii_lowercase();
    let mut parts = tag.split(['-', '_']);
    let language = parts.next().unwrap_or("");
    let code = if language == "es" {
        // A script subtag, such as Latn, can come before the region.
        match parts.find(|part| part.len() != 4) {
            Some(
                "419" | "ar" | "bo" | "br" | "bz" | "cl" | "co" | "cr" | "cu" | "do" | "ec" | "gt"
                | "hn" | "mx" | "ni" | "pa" | "pe" | "pr" | "py" | "sv" | "us" | "uy" | "ve",
            ) => "es-419",
            _ => "es-ES",
        }
    } else {
        language
    };
    CODES[1..]
        .iter()
        .position(|&item| item == code)
        .unwrap_or(0)
}

impl Model {
    pub(super) fn lang(&self) -> usize {
        if let Some(s) = self.prefs["language"]
            .as_str()
            .filter(|s| *s != "auto" && !s.is_empty())
        {
            return language_index(s);
        }
        for key in ["LC_ALL", "LC_MESSAGES", "LANG", "LANGUAGE"] {
            if let Ok(v) = std::env::var(key)
                && !v.is_empty()
            {
                return language_index(v.split(':').next().unwrap_or(&v));
            }
        }
        0
    }
    pub(super) fn tr<'a>(&self, s: &'a str) -> &'a str {
        use std::sync::LazyLock;
        static TABLE: LazyLock<HashMap<&str, Vec<&str>>> = LazyLock::new(|| {
            include_str!("translations.txt")
                .lines()
                .map(|line| {
                    let mut it = line.split('\t');
                    (it.next().unwrap_or(""), it.collect())
                })
                .collect()
        });
        if self.language == 0 {
            return s;
        }
        TABLE
            .get(s)
            .and_then(|v| v.get(self.language - 1))
            .copied()
            .filter(|s| !s.is_empty())
            .unwrap_or(s)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_codes_and_terminal_locales_select_the_expected_column() {
        for (column, &code) in CODES[1..].iter().enumerate() {
            assert_eq!(language_index(code), column, "{code}");
        }
        for (locale, expected) in [
            ("hi_IN.UTF-8", "hi"),
            ("es", "es-ES"),
            ("ES_es.UTF-8@euro", "es-ES"),
            ("es_MX.UTF-8", "es-419"),
            ("es-Latn-AR", "es-419"),
            ("es_CO", "es-419"),
            ("es_419", "es-419"),
            ("it_IT", "it"),
            ("fr_CA", "fr"),
            ("pt_BR", "pt"),
            ("pt_PT", "pt"),
            ("pl_PL", "pl"),
            ("de_AT", "de"),
            ("da_DK", "da"),
            ("zh_CN", "zh"),
            ("C.UTF-8", "en"),
            ("sv_SE", "en"),
        ] {
            assert_eq!(CODES[1 + language_index(locale)], expected, "{locale}");
        }
    }

    #[test]
    fn every_language_has_a_translation_for_each_message() {
        for row in include_str!("translations.txt").lines() {
            let fields: Vec<_> = row.split('\t').collect();
            let key = fields[0];
            assert_eq!(fields.len(), CODES.len() - 1, "{key}");
            for (text, code) in fields.iter().zip(&CODES[1..]) {
                assert!(!text.trim().is_empty(), "{code}: {key}");
                for placeholder in ["%d", "%s", "%q"] {
                    assert_eq!(
                        text.matches(placeholder).count(),
                        key.matches(placeholder).count(),
                        "{code}: {key}"
                    );
                }
            }
        }
    }
}
