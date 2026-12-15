use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::str::Split;

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Locale {
    #[default]
    Ru,
    En,
}

impl Locale {
    pub(crate) const fn as_str(self) -> &'static str {
        match self {
            Self::Ru => "ru",
            Self::En => "en",
        }
    }

    pub(crate) fn parse(raw: &str) -> Option<Self> {
        let primary = raw
            .trim()
            .split(['-', '_'])
            .next()
            .unwrap_or("")
            .to_ascii_lowercase();
        match primary.as_str() {
            "ru" => Some(Self::Ru),
            "en" => Some(Self::En),
            _ => None,
        }
    }

    pub(crate) fn from_db(raw: &str) -> Self {
        Self::parse(raw).unwrap_or_default()
    }

    pub(crate) fn from_accept_language(header: Option<&str>) -> Self {
        let Some(raw) = header.map(str::trim).filter(|text| !text.is_empty()) else {
            return Self::Ru;
        };
        let mut best: Option<WeightedLocale> = None;
        for segment in raw.split(',') {
            let Some(candidate) = parse_weighted_tag(segment) else {
                continue;
            };
            if best.is_none_or(|current| candidate.weight > current.weight) {
                best = Some(candidate);
            }
        }
        best.map_or(Self::En, |winner| winner.locale)
    }
}

#[derive(Clone, Copy)]
struct WeightedLocale {
    locale: Locale,
    weight: u16,
}

fn parse_weighted_tag(segment: &str) -> Option<WeightedLocale> {
    let mut parts = segment.split(';');
    let locale = Locale::parse(parts.next()?)?;
    let weight = parse_quality(parts)?;
    (weight > 0).then_some(WeightedLocale { locale, weight })
}

fn parse_quality(attributes: Split<'_, char>) -> Option<u16> {
    for attribute in attributes {
        let Some((key, number)) = attribute.split_once('=') else {
            continue;
        };
        if key.trim().eq_ignore_ascii_case("q") {
            return parse_qvalue(number.trim());
        }
    }
    Some(1000)
}

fn parse_qvalue(raw: &str) -> Option<u16> {
    let (whole, frac) = raw.split_once('.').unwrap_or((raw, ""));
    if frac.len() > 3 || !frac.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    match whole {
        "1" => frac.bytes().all(|byte| byte == b'0').then_some(1000),
        "0" => {
            let padded = format!("{frac:0<3}");
            padded.parse::<u16>().ok()
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::Locale;

    #[test]
    fn parses_supported_locale_tags() {
        assert_eq!(Locale::parse("ru"), Some(Locale::Ru), "ru");
        assert_eq!(Locale::parse("ru-RU"), Some(Locale::Ru), "ru-RU");
        assert_eq!(Locale::parse("en"), Some(Locale::En), "en");
        assert_eq!(Locale::parse("en_US"), Some(Locale::En), "en_US");
        assert_eq!(Locale::parse("fr"), None, "unsupported");
    }

    #[test]
    fn detects_locale_from_accept_language_header() {
        assert_eq!(
            Locale::from_accept_language(Some("en-US,en;q=0.9,ru;q=0.8")),
            Locale::En,
            "english preferred"
        );
        assert_eq!(
            Locale::from_accept_language(Some("ru-RU,ru;q=0.9,en;q=0.8")),
            Locale::Ru,
            "russian preferred"
        );
        assert_eq!(
            Locale::from_accept_language(Some("de-DE,de;q=0.9")),
            Locale::En,
            "non-russian fallback to english"
        );
        assert_eq!(
            Locale::from_accept_language(None),
            Locale::Ru,
            "missing header keeps default"
        );
    }

    #[test]
    fn honors_accept_language_quality_weights() {
        let cases = [
            ("ru;q=0.5, en;q=0.9", Locale::En),
            ("ru;q=0, en;q=0.8", Locale::En),
            ("de, en-GB;q=0.7, ru;q=0.8", Locale::Ru),
            ("ru;q=0.8, en;q=0.8", Locale::Ru),
            ("en;q=bad, ru;q=0.5", Locale::Ru),
        ];
        for (header, expected) in cases {
            assert_eq!(
                Locale::from_accept_language(Some(header)),
                expected,
                "header: {header}"
            );
        }
    }
}
