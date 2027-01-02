use crate::domain::project::validated_key;
use sqlx::{Postgres, postgres::PgArguments, query::QueryAs, types::Decimal};

/// Parsed search input combining escaped substring matching, optional task key
/// components (`KEY-42`, `KEY-4`, `KEY-`) or bare task number, and split RU/EN
/// terms for mixed-language full-text search.
pub(super) struct ParsedSearch {
    pub raw: String,
    pub like_pattern: String,
    pub key_project: Option<String>,
    pub key_number: Option<Decimal>,
    pub key_number_prefix: Option<String>,
    pub bare_number: Option<Decimal>,
    pub ru_terms: String,
    pub en_terms: String,
}

impl ParsedSearch {
    pub(super) fn parse(input: &str) -> Self {
        let raw = input.trim().to_owned();
        let like_pattern = escape_like_pattern(&raw);
        let key = parse_key_query(&raw);
        let bare_number = parse_bare_number(&raw);
        let (ru_terms, en_terms) = split_mixed_language_terms(&raw);
        Self {
            raw,
            like_pattern,
            key_project: key.project,
            key_number: key.number,
            key_number_prefix: key.number_prefix,
            bare_number,
            ru_terms,
            en_terms,
        }
    }

    pub(super) fn bind_to<Row>(
        self,
        statement: QueryAs<'_, Postgres, Row, PgArguments>,
    ) -> QueryAs<'_, Postgres, Row, PgArguments> {
        statement
            .bind(self.raw)
            .bind(self.like_pattern)
            .bind(self.key_project)
            .bind(self.key_number)
            .bind(self.key_number_prefix)
            .bind(self.ru_terms)
            .bind(self.en_terms)
            .bind(self.bare_number)
    }
}

fn escape_like_pattern(query: &str) -> String {
    let lowered = query.to_lowercase();
    let mut escaped = String::with_capacity(lowered.len().saturating_add(2));
    escaped.push('%');
    for ch in lowered.chars() {
        if matches!(ch, '\\' | '%' | '_') {
            escaped.push('\\');
        }
        escaped.push(ch);
    }
    escaped.push('%');
    escaped
}

#[derive(Default)]
struct KeyParts {
    project: Option<String>,
    number: Option<Decimal>,
    number_prefix: Option<String>,
}

fn parse_key_query(query: &str) -> KeyParts {
    let Some((prefix, suffix)) = (!query.chars().any(char::is_whitespace))
        .then(|| query.rsplit_once('-'))
        .flatten()
        .filter(|(prefix, _)| validated_key(prefix).is_ok())
    else {
        return KeyParts::default();
    };
    let project = prefix.to_ascii_uppercase();
    if suffix.is_empty() {
        return KeyParts::prefix_only(project);
    }
    if !suffix.bytes().all(|byte| byte.is_ascii_digit()) {
        return KeyParts::default();
    }
    KeyParts {
        project: Some(project),
        number: parse_positive_number(suffix),
        number_prefix: Some(format!("{suffix}%")),
    }
}

impl KeyParts {
    fn prefix_only(project: String) -> Self {
        Self {
            project: Some(project),
            number: None,
            number_prefix: Some("%".to_owned()),
        }
    }
}

fn parse_bare_number(query: &str) -> Option<Decimal> {
    if query.is_empty() || !query.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    parse_positive_number(query)
}

fn parse_positive_number(digits: &str) -> Option<Decimal> {
    if digits.starts_with('0') {
        return None;
    }
    digits
        .parse::<u64>()
        .ok()
        .filter(|number| *number > 0)
        .map(Decimal::from)
}

fn split_mixed_language_terms(query: &str) -> (String, String) {
    let mut cyrillic = Vec::new();
    let mut latin = Vec::new();
    for token in query.split(|ch: char| !ch.is_alphanumeric()) {
        if token.is_empty() {
            continue;
        }
        if token.chars().any(is_cyrillic) {
            cyrillic.push(token);
        } else if token.chars().any(|ch| ch.is_ascii_alphanumeric()) {
            latin.push(token);
        } else {
            // Non-Cyrillic, non-ASCII tokens are handled by the full query FTS/LIKE path.
        }
    }
    if cyrillic.is_empty() || latin.is_empty() {
        return (String::new(), String::new());
    }
    (cyrillic.join(" "), latin.join(" "))
}

const fn is_cyrillic(ch: char) -> bool {
    matches!(ch, '\u{0400}'..='\u{052F}' | '\u{2DE0}'..='\u{2DFF}' | '\u{A640}'..='\u{A69F}')
}

#[cfg(test)]
mod tests {
    use super::ParsedSearch;
    use sqlx::types::Decimal;

    #[test]
    fn parses_exact_and_prefix_task_keys() {
        let exact = ParsedSearch::parse("  web-42  ");
        assert_eq!(exact.raw, "web-42");
        assert_eq!(exact.key_project.as_deref(), Some("WEB"));
        assert_eq!(exact.key_number, Some(Decimal::from(42)));
        assert_eq!(exact.key_number_prefix.as_deref(), Some("42%"));
        assert_eq!(exact.bare_number, None);

        let trailing = ParsedSearch::parse("OPS-");
        assert_eq!(trailing.key_project.as_deref(), Some("OPS"));
        assert_eq!(trailing.key_number, None);
        assert_eq!(trailing.key_number_prefix.as_deref(), Some("%"));
    }

    #[test]
    fn rejects_invalid_or_leading_zero_key_numbers() {
        let leading_zero = ParsedSearch::parse("WEB-04");
        assert_eq!(leading_zero.key_project.as_deref(), Some("WEB"));
        assert_eq!(leading_zero.key_number, None);
        assert_eq!(leading_zero.key_number_prefix.as_deref(), Some("04%"));

        let hyphen_words = ParsedSearch::parse("foo-bar");
        assert_eq!(hyphen_words.key_project, None);
        assert_eq!(hyphen_words.key_number, None);
        assert_eq!(hyphen_words.key_number_prefix, None);
    }

    #[test]
    fn parses_bare_positive_numbers_and_escapes_like() {
        let number = ParsedSearch::parse("42");
        assert_eq!(number.bare_number, Some(Decimal::from(42)));
        assert_eq!(number.key_project, None);

        let zero = ParsedSearch::parse("0");
        assert_eq!(zero.bare_number, None);

        let special = ParsedSearch::parse("100%_edge\\case");
        assert_eq!(special.like_pattern, "%100\\%\\_edge\\\\case%");
    }

    #[test]
    fn splits_only_mixed_cyrillic_and_latin_queries() {
        let mixed = ParsedSearch::parse("обновление webhooks");
        assert_eq!(mixed.ru_terms, "обновление");
        assert_eq!(mixed.en_terms, "webhooks");

        let ru_only = ParsedSearch::parse("обновление сессий");
        assert!(ru_only.ru_terms.is_empty(), "pure RU needs no mixed query");
        assert!(ru_only.en_terms.is_empty(), "pure RU has no EN terms");

        let en_only = ParsedSearch::parse("running webhooks");
        assert!(en_only.ru_terms.is_empty(), "pure EN has no RU terms");
        assert!(en_only.en_terms.is_empty(), "pure EN needs no mixed query");
    }
}
