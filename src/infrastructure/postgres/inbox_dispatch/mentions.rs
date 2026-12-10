use super::Tx;
use sqlx::FromRow;
use std::collections::{BTreeSet, HashMap};
use std::iter::Peekable;
use uuid::Uuid;

#[derive(Debug, PartialEq, Eq)]
struct MentionCandidate {
    exact: String,
    trimmed: String,
}

#[derive(FromRow)]
struct MemberLogin {
    id: Uuid,
    login: String,
}

pub(in crate::infrastructure::postgres) async fn resolve(
    tx: &mut Tx,
    project_id: Uuid,
    body: Option<&str>,
) -> Result<Vec<Uuid>, sqlx::Error> {
    let Some(text) = body else {
        return Ok(Vec::new());
    };
    let candidates = extract_candidates(text);
    if candidates.is_empty() {
        return Ok(Vec::new());
    }
    let lookups = collect_lookups(&candidates);
    let rows: Vec<MemberLogin> = sqlx::query_as(
        "SELECT u.id, u.login FROM users u
         JOIN project_members pm ON pm.user_id = u.id
         WHERE pm.project_id = $1 AND u.is_active AND u.login = ANY($2)",
    )
    .bind(project_id)
    .bind(lookups)
    .fetch_all(&mut **tx)
    .await?;
    Ok(match_candidates(&candidates, rows))
}

fn collect_lookups(candidates: &[MentionCandidate]) -> Vec<String> {
    let mut set = BTreeSet::new();
    for candidate in candidates {
        let _ = set.insert(candidate.exact.clone());
        if !candidate.trimmed.is_empty() {
            let _ = set.insert(candidate.trimmed.clone());
        }
    }
    set.into_iter().collect()
}

fn match_candidates(candidates: &[MentionCandidate], rows: Vec<MemberLogin>) -> Vec<Uuid> {
    let by_login: HashMap<String, Uuid> = rows
        .into_iter()
        .map(|member| (member.login, member.id))
        .collect();
    let mut resolved = BTreeSet::new();
    for candidate in candidates {
        let found = by_login
            .get(&candidate.exact)
            .or_else(|| by_login.get(&candidate.trimmed));
        if let Some(&user_id) = found {
            let _ = resolved.insert(user_id);
        }
    }
    resolved.into_iter().collect()
}

fn extract_candidates(text: &str) -> Vec<MentionCandidate> {
    let mut found = Vec::new();
    let mut chars = text.char_indices().peekable();
    let mut prev: Option<char> = None;
    while let Some((_, ch)) = chars.next() {
        if ch == '@' && !prev.is_some_and(blocks_mention) {
            let token = consume_login(&mut chars);
            push_candidate(&mut found, &token);
            prev = token.chars().last().or(Some('@'));
        } else {
            prev = Some(ch);
        }
    }
    found
}

fn push_candidate(found: &mut Vec<MentionCandidate>, token: &str) {
    if token.is_empty() {
        return;
    }
    let exact = token.to_ascii_lowercase();
    let trimmed = exact.trim_end_matches('.').to_owned();
    found.push(MentionCandidate { exact, trimmed });
}

fn consume_login<Iter>(chars: &mut Peekable<Iter>) -> String
where
    Iter: Iterator<Item = (usize, char)>,
{
    let mut token = String::new();
    while let Some(&(_, next)) = chars.peek() {
        if is_login_char(next) {
            token.push(next);
            let _ = chars.next();
        } else {
            break;
        }
    }
    token
}

const fn is_login_char(ch: char) -> bool {
    ch.is_ascii_alphanumeric() || matches!(ch, '_' | '.' | '-')
}

const fn blocks_mention(ch: char) -> bool {
    is_login_char(ch) || ch == '@'
}

#[cfg(test)]
mod tests {
    use super::{MentionCandidate, extract_candidates};

    #[test]
    fn parses_mentions_and_strips_trailing_punctuation() {
        let found = extract_candidates("Hi @Alice.Smith., cc user@example.com and (@Bob-1) @@nope");
        assert_eq!(
            found,
            vec![
                MentionCandidate {
                    exact: String::from("alice.smith."),
                    trimmed: String::from("alice.smith"),
                },
                MentionCandidate {
                    exact: String::from("bob-1"),
                    trimmed: String::from("bob-1"),
                },
            ]
        );
    }
}
