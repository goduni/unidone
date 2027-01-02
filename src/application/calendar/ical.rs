use super::model::{CalendarFeedReminder, CalendarFeedSnapshot, CalendarFeedTask};
use crate::{TaskPriority, domain::locale::Locale};
use std::{fmt::Write as _, iter::Peekable, str::Chars};
use time::{Duration, OffsetDateTime, UtcOffset};

const CRLF: &str = "\r\n";
const MAX_LINE_OCTETS: usize = 75;
const TASK_EVENT_DURATION_MINUTES: i64 = 30;
const REMINDER_EVENT_DURATION_MINUTES: i64 = 15;
const MAX_DESCRIPTION_CHARS: usize = 2000;

struct RenderContext<'cfg> {
    locale: Locale,
    public_base: Option<&'cfg str>,
    dtstamp: String,
}

/// Renders a valid RFC 5545 `VCALENDAR` document containing task deadlines and reminders.
pub(crate) fn render_ics(
    snapshot: &CalendarFeedSnapshot,
    public_base_url: Option<&str>,
    generated_at: OffsetDateTime,
) -> String {
    let mut output = String::with_capacity(512);
    let context = RenderContext {
        locale: snapshot.locale,
        public_base: sanitize_uri_base(public_base_url),
        dtstamp: format_utc_timestamp(generated_at),
    };
    append_calendar_header(&mut output, context.locale);
    for task in &snapshot.tasks {
        append_task_event(&mut output, task, &context);
    }
    for reminder in &snapshot.reminders {
        append_reminder_event(&mut output, reminder, &context);
    }
    push_folded_line(&mut output, "END:VCALENDAR");
    output
}

fn append_calendar_header(output: &mut String, locale: Locale) {
    let name = escape_text(calname(locale));
    push_folded_line(output, "BEGIN:VCALENDAR");
    push_folded_line(output, "VERSION:2.0");
    push_folded_line(output, "PRODID:-//Unidone//Calendar Feed//EN");
    push_folded_line(output, "CALSCALE:GREGORIAN");
    push_folded_line(output, "METHOD:PUBLISH");
    push_folded_line(output, &format!("X-WR-CALNAME:{name}"));
    push_folded_line(output, "REFRESH-INTERVAL;VALUE=DURATION:PT15M");
    push_folded_line(output, "X-PUBLISHED-TTL:PT15M");
}

const fn calname(locale: Locale) -> &'static str {
    match locale {
        Locale::Ru => "Unidone — Сроки и напоминания",
        Locale::En => "Unidone — Deadlines & Reminders",
    }
}

fn append_task_event(output: &mut String, task: &CalendarFeedTask, context: &RenderContext<'_>) {
    let start = format_utc_timestamp(task.due_at);
    let end = format_utc_timestamp(add_minutes(task.due_at, TASK_EVENT_DURATION_MINUTES));
    let modified = format_utc_timestamp(task.updated_at);
    push_folded_line(output, "BEGIN:VEVENT");
    push_folded_line(output, &format!("UID:task-{}@unidone", task.id));
    push_folded_line(output, &format!("DTSTAMP:{}", context.dtstamp));
    push_folded_line(output, &format!("DTSTART:{start}"));
    push_folded_line(output, &format!("DTEND:{end}"));
    push_folded_line(output, &format!("LAST-MODIFIED:{modified}"));
    append_task_details(output, task, context);
    push_folded_line(output, "END:VEVENT");
}

fn append_task_details(output: &mut String, task: &CalendarFeedTask, context: &RenderContext<'_>) {
    let summary = escape_text(&format!("{}: {}", task.reference, task.title));
    let description = escape_text(&build_task_description(task, context.locale));
    let categories = format!("Unidone,{}", escape_text(&task.project_name));
    push_folded_line(output, &format!("SUMMARY:{summary}"));
    push_folded_line(output, &format!("DESCRIPTION:{description}"));
    if let Some(base) = context.public_base {
        let link = format!(
            "{base}/spaces/{}/projects/{}/tasks/{}",
            task.space_id, task.project_id, task.id
        );
        push_folded_line(output, &format!("URL:{link}"));
    }
    push_folded_line(output, &format!("CATEGORIES:{categories}"));
    let priority = rfc5545_priority(task.priority);
    if priority > 0 {
        push_folded_line(output, &format!("PRIORITY:{priority}"));
    }
}

fn append_reminder_event(
    output: &mut String,
    reminder: &CalendarFeedReminder,
    context: &RenderContext<'_>,
) {
    let start = format_utc_timestamp(reminder.remind_at);
    let end = format_utc_timestamp(add_minutes(
        reminder.remind_at,
        REMINDER_EVENT_DURATION_MINUTES,
    ));
    push_folded_line(output, "BEGIN:VEVENT");
    push_folded_line(output, &format!("UID:reminder-{}@unidone", reminder.id));
    push_folded_line(output, &format!("DTSTAMP:{}", context.dtstamp));
    push_folded_line(output, &format!("DTSTART:{start}"));
    push_folded_line(output, &format!("DTEND:{end}"));
    append_reminder_details(output, reminder, context);
    push_folded_line(output, "END:VEVENT");
}

fn append_reminder_details(
    output: &mut String,
    reminder: &CalendarFeedReminder,
    context: &RenderContext<'_>,
) {
    let summary = escape_text(&build_reminder_summary(reminder, context.locale));
    push_folded_line(output, &format!("SUMMARY:{summary}"));
    if let Some(note) = trimmed_non_empty(reminder.note.as_deref()) {
        let truncated = truncate_chars(note, MAX_DESCRIPTION_CHARS);
        push_folded_line(output, &format!("DESCRIPTION:{}", escape_text(&truncated)));
    }
    if let Some(base) = context.public_base {
        push_folded_line(output, &format!("URL:{}", reminder_url(base, reminder)));
    }
    let category = escape_text(reminder_label(context.locale));
    push_folded_line(output, &format!("CATEGORIES:Unidone,{category}"));
}

fn reminder_url(base: &str, reminder: &CalendarFeedReminder) -> String {
    match (reminder.space_id, reminder.project_id, reminder.task_id) {
        (Some(space_id), Some(project_id), Some(task_id)) => {
            format!("{base}/spaces/{space_id}/projects/{project_id}/tasks/{task_id}")
        }
        _ => format!("{base}/home?section=reminders"),
    }
}

const fn reminder_label(locale: Locale) -> &'static str {
    match locale {
        Locale::Ru => "Напоминание",
        Locale::En => "Reminder",
    }
}

fn build_reminder_summary(reminder: &CalendarFeedReminder, locale: Locale) -> String {
    let prefix = reminder_label(locale);
    reminder.task_key.as_deref().map_or_else(
        || format!("[{prefix}] {}", reminder.title),
        |key| format!("[{prefix}] {key}: {}", reminder.title),
    )
}

fn build_task_description(task: &CalendarFeedTask, locale: Locale) -> String {
    let (project_label, status_label, priority_label) = match locale {
        Locale::Ru => ("Проект", "Статус", "Приоритет"),
        Locale::En => ("Project", "Status", "Priority"),
    };
    let mut lines = format!(
        "{project_label}: {}\n{status_label}: {}",
        task.project_name, task.status_name
    );
    if task.priority != TaskPriority::None {
        let label = localized_priority(task.priority, locale);
        let _ = write!(lines, "\n{priority_label}: {label}");
    }
    if let Some(body) = trimmed_non_empty(task.description.as_deref()) {
        lines.push_str("\n\n");
        lines.push_str(&truncate_chars(body, MAX_DESCRIPTION_CHARS));
    }
    lines
}

fn trimmed_non_empty(raw: Option<&str>) -> Option<&str> {
    raw.map(str::trim).filter(|text| !text.is_empty())
}

fn add_minutes(moment: OffsetDateTime, minutes: i64) -> OffsetDateTime {
    moment
        .checked_add(Duration::minutes(minutes))
        .unwrap_or(moment)
}

const fn localized_priority(priority: TaskPriority, locale: Locale) -> &'static str {
    match (priority, locale) {
        (TaskPriority::Urgent, Locale::Ru) => "Срочный",
        (TaskPriority::Urgent, Locale::En) => "Urgent",
        (TaskPriority::High, Locale::Ru) => "Высокий",
        (TaskPriority::High, Locale::En) => "High",
        (TaskPriority::Medium, Locale::Ru) => "Средний",
        (TaskPriority::Medium, Locale::En) => "Medium",
        (TaskPriority::Low, Locale::Ru) => "Низкий",
        (TaskPriority::Low, Locale::En) => "Low",
        (TaskPriority::None, Locale::Ru) => "Без приоритета",
        (TaskPriority::None, Locale::En) => "None",
    }
}

const fn rfc5545_priority(priority: TaskPriority) -> u8 {
    match priority {
        TaskPriority::Urgent => 1,
        TaskPriority::High => 3,
        TaskPriority::Medium => 5,
        TaskPriority::Low => 7,
        TaskPriority::None => 0,
    }
}

fn format_utc_timestamp(moment: OffsetDateTime) -> String {
    let utc = moment.to_offset(UtcOffset::UTC);
    let month_num = u8::from(utc.month());
    format!(
        "{:04}{:02}{:02}T{:02}{:02}{:02}Z",
        utc.year(),
        month_num,
        utc.day(),
        utc.hour(),
        utc.minute(),
        utc.second()
    )
}

fn sanitize_uri_base(raw: Option<&str>) -> Option<&str> {
    raw.map(str::trim)
        .filter(|base| is_safe_uri_base(base))
        .map(|base| base.trim_end_matches('/'))
}

fn is_safe_uri_base(base: &str) -> bool {
    (base.starts_with("https://") || base.starts_with("http://"))
        && !base
            .chars()
            .any(|character| character.is_control() || character.is_whitespace())
}

fn truncate_chars(text: &str, max_chars: usize) -> String {
    let mut clipped = String::new();
    let mut count = 0_usize;
    for character in text.chars() {
        if count >= max_chars {
            clipped.push('…');
            return clipped;
        }
        clipped.push(character);
        count = count.saturating_add(1);
    }
    clipped
}

/// Escapes RFC 5545 TEXT values and strips disallowed ASCII control characters.
pub(crate) fn escape_text(raw: &str) -> String {
    let mut escaped = String::with_capacity(raw.len());
    let mut chars = raw.chars().peekable();
    while let Some(character) = chars.next() {
        append_escaped_char(&mut escaped, character, &mut chars);
    }
    escaped
}

fn append_escaped_char(escaped: &mut String, character: char, chars: &mut Peekable<Chars<'_>>) {
    match character {
        '\\' => escaped.push_str("\\\\"),
        ';' => escaped.push_str("\\;"),
        ',' => escaped.push_str("\\,"),
        '\r' => {
            if chars.peek() == Some(&'\n') {
                let _ = chars.next();
            }
            escaped.push_str("\\n");
        }
        '\n' => escaped.push_str("\\n"),
        '\t' => escaped.push(' '),
        other if other.is_control() => {}
        other => escaped.push(other),
    }
}

/// Writes one RFC 5545 content line folded to at most 75 UTF-8 octets per physical line.
pub(crate) fn push_folded_line(output: &mut String, line: &str) {
    if line.len() <= MAX_LINE_OCTETS {
        output.push_str(line);
        output.push_str(CRLF);
        return;
    }

    let mut octets_on_line = 0_usize;
    for character in line.chars() {
        let char_octets = character.len_utf8();
        if octets_on_line > 0 && octets_on_line.saturating_add(char_octets) > MAX_LINE_OCTETS {
            output.push_str(CRLF);
            output.push(' ');
            octets_on_line = 1;
        }
        output.push(character);
        octets_on_line = octets_on_line.saturating_add(char_octets);
    }
    output.push_str(CRLF);
}

#[cfg(test)]
mod tests {
    use super::{
        CalendarFeedReminder, CalendarFeedSnapshot, CalendarFeedTask, MAX_LINE_OCTETS, escape_text,
        push_folded_line, render_ics,
    };
    use crate::{TaskPriority, domain::locale::Locale};
    use time::{Date, Month, OffsetDateTime, Time, UtcOffset};
    use uuid::Uuid;

    fn utc_moment(ymd: (i32, Month, u8), hm: (u8, u8)) -> OffsetDateTime {
        Date::from_calendar_date(ymd.0, ymd.1, ymd.2)
            .expect("valid date")
            .with_time(Time::from_hms(hm.0, hm.1, 0).expect("valid time"))
            .assume_offset(UtcOffset::UTC)
    }

    fn append_unfolded_line(logical: &mut Vec<String>, physical: &str) {
        if let Some(continuation) = physical.strip_prefix(' ') {
            if let Some(previous) = logical.last_mut() {
                previous.push_str(continuation);
            }
        } else {
            logical.push(physical.to_owned());
        }
    }

    fn unfold_ics_lines(ics: &str) -> Vec<String> {
        let mut logical: Vec<String> = Vec::new();
        for physical in ics.split("\r\n").filter(|line| !line.is_empty()) {
            append_unfolded_line(&mut logical, physical);
        }
        logical
    }

    fn assert_strict_rfc5545_framing(ics: &str) {
        assert!(
            !ics.replace("\r\n", "").contains(['\r', '\n']),
            "every line break must be strict CRLF"
        );
        for physical in ics.trim_end_matches("\r\n").split("\r\n") {
            assert!(
                physical.len() <= MAX_LINE_OCTETS,
                "physical line exceeded 75 octets: {} bytes ({physical:?})",
                physical.len()
            );
        }
    }

    fn sample_task() -> CalendarFeedTask {
        CalendarFeedTask {
            id: Uuid::from_u128(1),
            space_id: Uuid::from_u128(2),
            project_id: Uuid::from_u128(3),
            project_name: String::from("Ядро, релиз; v2"),
            reference: String::from("CORE-42"),
            title: String::from("Проверить iCal, фид; и переносы"),
            description: Some(String::from("Первый абзац\nВторой абзац \\ тест")),
            due_at: utc_moment((2027, Month::March, 15), (14, 30)),
            updated_at: utc_moment((2027, Month::March, 10), (9, 0)),
            priority: TaskPriority::High,
            status_name: String::from("В работе"),
        }
    }

    fn linked_reminder() -> CalendarFeedReminder {
        CalendarFeedReminder {
            id: Uuid::from_u128(4),
            space_id: Some(Uuid::from_u128(2)),
            project_id: Some(Uuid::from_u128(3)),
            task_id: Some(Uuid::from_u128(1)),
            task_key: Some(String::from("CORE-42")),
            title: String::from("Созвон по задаче"),
            remind_at: utc_moment((2027, Month::March, 15), (12, 0)),
            note: Some(String::from("Подготовить демо, слайды; ссылки")),
        }
    }

    fn standalone_reminder() -> CalendarFeedReminder {
        CalendarFeedReminder {
            id: Uuid::from_u128(5),
            space_id: None,
            project_id: None,
            task_id: None,
            task_key: None,
            title: String::from("Личное напоминание"),
            remind_at: utc_moment((2027, Month::March, 16), (8, 15)),
            note: None,
        }
    }

    fn sample_snapshot() -> CalendarFeedSnapshot {
        CalendarFeedSnapshot {
            locale: Locale::Ru,
            tasks: vec![sample_task()],
            reminders: vec![linked_reminder(), standalone_reminder()],
        }
    }

    fn minimal_en_snapshot() -> CalendarFeedSnapshot {
        CalendarFeedSnapshot {
            locale: Locale::En,
            tasks: vec![CalendarFeedTask {
                id: Uuid::from_u128(9),
                space_id: Uuid::from_u128(10),
                project_id: Uuid::from_u128(11),
                project_name: String::from("Ops"),
                reference: String::from("OPS-1"),
                title: String::from("Ship"),
                description: None,
                due_at: utc_moment((2027, Month::April, 1), (9, 0)),
                updated_at: utc_moment((2027, Month::April, 1), (8, 0)),
                priority: TaskPriority::None,
                status_name: String::from("Todo"),
            }],
            reminders: Vec::new(),
        }
    }

    #[test]
    fn escapes_rfc5545_special_characters_and_strips_controls() {
        let raw = "Line 1, with; semi \\ slash\r\nLine 2\nLine 3\rLine 4\tTab\x00\x07Done";
        let escaped = escape_text(raw);
        assert_eq!(
            escaped, "Line 1\\, with\\; semi \\\\ slash\\nLine 2\\nLine 3\\nLine 4 TabDone",
            "RFC 5545 TEXT escaping"
        );
    }

    #[test]
    fn folds_utf8_cyrillic_and_emoji_lines_within_75_octets() {
        let input = format!(
            "SUMMARY:UNIDONE-11: {} 🚀 {}",
            "Очень длинное название задачи на русском языке для проверки сворачивания строк",
            "и ещё немного текста"
        );
        let mut folded = String::new();
        push_folded_line(&mut folded, &input);
        assert!(folded.ends_with("\r\n"), "must terminate with CRLF");
        assert_strict_rfc5545_framing(&folded);
        assert_eq!(
            unfold_ics_lines(&folded),
            vec![input],
            "unfolding must recover exact UTF-8 line"
        );
    }

    #[test]
    fn renders_valid_vcalendar_with_tasks_and_reminders() {
        let snapshot = sample_snapshot();
        let generated_at = utc_moment((2027, Month::March, 12), (10, 0));
        let ics = render_ics(&snapshot, Some("https://tasks.example.org/"), generated_at);
        assert_strict_rfc5545_framing(&ics);
        let lines = unfold_ics_lines(&ics);
        assert_eq!(
            lines.first().map(String::as_str),
            Some("BEGIN:VCALENDAR"),
            "calendar start"
        );
        assert_eq!(
            lines.last().map(String::as_str),
            Some("END:VCALENDAR"),
            "calendar end"
        );
        assert_task_event_lines(&lines);
        assert_reminder_event_lines(&lines);
    }

    fn assert_task_event_lines(lines: &[String]) {
        let task_id = Uuid::from_u128(1);
        let space_id = Uuid::from_u128(2);
        let project_id = Uuid::from_u128(3);
        let expected_url = format!(
            "URL:https://tasks.example.org/spaces/{space_id}/projects/{project_id}/tasks/{task_id}"
        );
        for expected in [
            String::from("VERSION:2.0"),
            format!("UID:task-{task_id}@unidone"),
            String::from("DTSTART:20270315T143000Z"),
            String::from("DTEND:20270315T150000Z"),
            String::from("SUMMARY:CORE-42: Проверить iCal\\, фид\\; и переносы"),
            expected_url,
            String::from("PRIORITY:3"),
        ] {
            assert!(
                lines.contains(&expected),
                "missing expected task iCal line: {expected}"
            );
        }
    }

    fn assert_reminder_event_lines(lines: &[String]) {
        let reminder_id = Uuid::from_u128(4);
        for expected in [
            format!("UID:reminder-{reminder_id}@unidone"),
            String::from("SUMMARY:[Напоминание] CORE-42: Созвон по задаче"),
            String::from("URL:https://tasks.example.org/home?section=reminders"),
        ] {
            assert!(
                lines.contains(&expected),
                "missing expected reminder iCal line: {expected}"
            );
        }
    }

    #[test]
    fn omits_url_when_public_base_is_missing_or_unsafe() {
        let snapshot = minimal_en_snapshot();
        let now = utc_moment((2027, Month::April, 1), (7, 0));
        let no_base = render_ics(&snapshot, None, now);
        assert!(!no_base.contains("URL:"), "no URL when base missing");
        let bad_base = render_ics(
            &snapshot,
            Some("https://evil.test\r\nSUMMARY:Injected"),
            now,
        );
        assert!(!bad_base.contains("URL:"), "unsafe base rejected");
        assert!(!bad_base.contains("Injected"), "no header injection");
    }
}
