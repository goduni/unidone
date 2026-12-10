use crate::domain::locale::Locale;
use serde_json::Value;
use time::{Month, OffsetDateTime, format_description::well_known::Rfc3339};
use uuid::Uuid;

pub(in crate::infrastructure) fn format(
    recipient: Uuid,
    kind: &str,
    details: &Value,
    locale: Locale,
) -> String {
    let mut parts: Vec<String> = Vec::new();
    if let Some(lead) = lead_text(recipient, kind, details, locale) {
        parts.push(String::from(lead));
    }
    let task_line = task_caption(details);
    if !task_line.is_empty() {
        parts.push(task_line);
    }
    push_detail_parts(&mut parts, kind, details, locale);
    parts.join(" · ")
}

fn push_detail_parts(parts: &mut Vec<String>, kind: &str, details: &Value, locale: Locale) {
    for field in ["name", "file_name", "note"] {
        if let Some(text) = str_field(details, field) {
            parts.push(text.to_owned());
        }
    }
    if let Some(role) = str_field(details, "role") {
        parts.push(String::from(role_label(role, locale)));
    }
    if (kind.starts_with("deadline_") || kind == "task_overdue")
        && let Some(due_at) = str_field(details, "due_at")
    {
        parts.push(format_due_timestamp(due_at, locale));
    }
}

fn task_caption(details: &Value) -> String {
    match (str_field(details, "task_key"), str_field(details, "title")) {
        (Some(key), Some(title)) => format!("{key} {title}"),
        (Some(key), None) => key.to_owned(),
        (None, Some(title)) => title.to_owned(),
        (None, None) => String::new(),
    }
}

fn str_field<'json>(details: &'json Value, key: &str) -> Option<&'json str> {
    details.get(key)?.as_str()
}

pub(in crate::infrastructure) fn role_label(role: &str, locale: Locale) -> &str {
    match (locale, role) {
        (Locale::Ru, "owner") => "владелец",
        (Locale::Ru, "administrator") => "администратор",
        (Locale::Ru, "member") => "участник",
        (Locale::Ru, "observer") => "наблюдатель",
        (Locale::En, "owner") => "owner",
        (Locale::En, "administrator") => "administrator",
        (Locale::En, "member") => "member",
        (Locale::En, "observer") => "observer",
        (_, other) => other,
    }
}

pub(in crate::infrastructure) fn format_due_timestamp(raw: &str, locale: Locale) -> String {
    let Ok(parsed) = OffsetDateTime::parse(raw, &Rfc3339) else {
        return raw.to_owned();
    };
    let day = parsed.day();
    let month = short_month(parsed.month(), locale);
    let hour = parsed.hour();
    let minute = parsed.minute();
    match locale {
        Locale::Ru => format!("{day} {month}, {hour:02}:{minute:02} UTC"),
        Locale::En => format!("{month} {day}, {hour:02}:{minute:02} UTC"),
    }
}

const fn short_month(month: Month, locale: Locale) -> &'static str {
    match locale {
        Locale::Ru => short_month_ru(month),
        Locale::En => short_month_en(month),
    }
}

const fn short_month_ru(month: Month) -> &'static str {
    match month {
        Month::January => "янв",
        Month::February => "фев",
        Month::March => "мар",
        Month::April => "апр",
        Month::May => "мая",
        Month::June => "июн",
        Month::July => "июл",
        Month::August => "авг",
        Month::September => "сен",
        Month::October => "окт",
        Month::November => "ноя",
        Month::December => "дек",
    }
}

const fn short_month_en(month: Month) -> &'static str {
    match month {
        Month::January => "Jan",
        Month::February => "Feb",
        Month::March => "Mar",
        Month::April => "Apr",
        Month::May => "May",
        Month::June => "Jun",
        Month::July => "Jul",
        Month::August => "Aug",
        Month::September => "Sep",
        Month::October => "Oct",
        Month::November => "Nov",
        Month::December => "Dec",
    }
}

#[derive(Clone, Copy, Eq, PartialEq)]
enum Subject {
    Recipient,
    Other,
}

fn subject_relation(recipient: Uuid, details: &Value) -> Subject {
    let matched = str_field(details, "user_id")
        .and_then(|raw| Uuid::parse_str(raw).ok())
        .is_some_and(|subject| subject == recipient);
    if matched {
        Subject::Recipient
    } else {
        Subject::Other
    }
}

fn lead_text(recipient: Uuid, kind: &str, details: &Value, locale: Locale) -> Option<&'static str> {
    let relation = subject_relation(recipient, details);
    match locale {
        Locale::Ru => lead_text_ru(kind, relation),
        Locale::En => lead_text_en(kind, relation),
    }
}

#[expect(
    clippy::too_many_lines,
    reason = "Maps every notification event kind to its Russian display lead text"
)]
fn lead_text_ru(kind: &str, relation: Subject) -> Option<&'static str> {
    match kind {
        "task_created" => Some("Новая задача"),
        "task_assigned" => Some("Вам назначили задачу"),
        "task_unassigned" => Some("С вас сняли задачу"),
        "task_completed" => Some("Задача выполнена"),
        "task_reopened" => Some("Задачу вернули в работу"),
        "task_moved" => Some("Задачу перенесли"),
        "task_edited" => Some("Обновили задачу"),
        "task_deleted" => Some("Задачу удалили"),
        "subtask_created" => Some("Новая подзадача"),
        "attachment_added" => Some("Новый файл в задаче"),
        "attachment_removed" => Some("Удалили файл из задачи"),
        "comment_created" => Some("Новый комментарий"),
        "comment_replied" => Some("Ответ на ваш комментарий"),
        "comment_mentioned" => Some("Вас упомянули в задаче"),
        "comment_removed" => Some("Ваш комментарий удалили"),
        "member_added" if relation == Subject::Recipient => Some("Вас добавили в команду"),
        "member_added" => Some("Новый участник"),
        "role_changed" if relation == Subject::Recipient => Some("Вам изменили роль"),
        "role_changed" => Some("Изменили роль участника"),
        "access_revoked" if relation == Subject::Recipient => Some("Вам закрыли доступ"),
        "access_revoked" => Some("Участника убрали из команды"),
        "space_deleted" => Some("Пространство удалили"),
        "project_deleted" => Some("Проект удалили"),
        "project_archived" => Some("Проект убрали в архив"),
        "project_restored" => Some("Проект вернули из архива"),
        "deadline_changed" => Some("Изменили срок"),
        "deadline_approaching" => Some("Скоро срок"),
        "task_overdue" => Some("Задача просрочена"),
        "personal_reminder" => Some("Напоминание"),
        _ => None,
    }
}

#[expect(
    clippy::too_many_lines,
    reason = "Maps every notification event kind to its English display lead text"
)]
fn lead_text_en(kind: &str, relation: Subject) -> Option<&'static str> {
    match kind {
        "task_created" => Some("New task"),
        "task_assigned" => Some("Task assigned to you"),
        "task_unassigned" => Some("Task unassigned from you"),
        "task_completed" => Some("Task completed"),
        "task_reopened" => Some("Task reopened"),
        "task_moved" => Some("Task moved"),
        "task_edited" => Some("Task updated"),
        "task_deleted" => Some("Task deleted"),
        "subtask_created" => Some("New subtask"),
        "attachment_added" => Some("New attachment"),
        "attachment_removed" => Some("Attachment removed"),
        "comment_created" => Some("New comment"),
        "comment_replied" => Some("Reply to your comment"),
        "comment_mentioned" => Some("You were mentioned"),
        "comment_removed" => Some("Your comment was removed"),
        "member_added" if relation == Subject::Recipient => Some("You were added to the team"),
        "member_added" => Some("New member"),
        "role_changed" if relation == Subject::Recipient => Some("Your role changed"),
        "role_changed" => Some("Member role changed"),
        "access_revoked" if relation == Subject::Recipient => Some("Your access was revoked"),
        "access_revoked" => Some("Member removed from team"),
        "space_deleted" => Some("Space deleted"),
        "project_deleted" => Some("Project deleted"),
        "project_archived" => Some("Project archived"),
        "project_restored" => Some("Project restored"),
        "deadline_changed" => Some("Deadline changed"),
        "deadline_approaching" => Some("Deadline approaching"),
        "task_overdue" => Some("Task overdue"),
        "personal_reminder" => Some("Reminder"),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::format;
    use crate::domain::locale::Locale;
    use serde_json::json;
    use uuid::Uuid;

    #[test]
    fn formats_summary_in_russian_and_english() {
        let details = json!({
            "task_key": "WEB-7",
            "title": "Release",
            "due_at": "2026-12-07T15:00:00Z",
        });
        let ru = format(Uuid::nil(), "deadline_changed", &details, Locale::Ru);
        let en = format(Uuid::nil(), "deadline_changed", &details, Locale::En);
        assert_eq!(ru, "Изменили срок · WEB-7 Release · 7 дек, 15:00 UTC", "ru");
        assert_eq!(
            en, "Deadline changed · WEB-7 Release · Dec 7, 15:00 UTC",
            "en"
        );
    }
}
