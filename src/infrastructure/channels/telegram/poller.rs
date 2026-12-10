use super::{ApiResponse, OutboundHtml, TelegramProvider, escape_html};
use crate::{
    application::{
        channels::{ChannelConfig, LinkTargetKind},
        events::LiveHub,
        shutdown::Shutdown,
    },
    domain::locale::Locale,
};
use serde::Deserialize;
use sha2::{Digest as _, Sha256};
use sqlx::{FromRow, PgPool, Postgres, Transaction};
use std::{sync::Arc, time::Duration};
use uuid::Uuid;

#[derive(Deserialize)]
struct Update {
    #[serde(rename = "update_id")]
    id: i64,
    message: Option<TelegramMessage>,
    channel_post: Option<TelegramMessage>,
    my_chat_member: Option<ChatMemberUpdated>,
}

#[derive(Deserialize)]
struct TelegramUser {
    language_code: Option<String>,
}

#[derive(Deserialize)]
struct TelegramMessage {
    chat: TelegramChat,
    from: Option<TelegramUser>,
    message_thread_id: Option<i64>,
    text: Option<String>,
}

#[derive(Deserialize)]
struct TelegramChat {
    id: i64,
    #[serde(rename = "type")]
    kind: String,
    title: Option<String>,
    username: Option<String>,
    first_name: Option<String>,
    last_name: Option<String>,
}

#[derive(Deserialize)]
struct ChatMemberUpdated {
    chat: TelegramChat,
    new_chat_member: ChatMemberStatus,
}

#[derive(Deserialize)]
struct ChatMemberStatus {
    status: String,
}

#[derive(FromRow)]
struct PendingLink {
    id: Uuid,
    owner_user_id: Uuid,
    owner_locale: String,
    space_id: Option<Uuid>,
    project_id: Option<Uuid>,
    target_kind: String,
}

struct PollerContext {
    pool: PgPool,
    provider: Arc<TelegramProvider>,
    events: LiveHub,
}

pub(in crate::infrastructure::channels) async fn run(
    pool: PgPool,
    provider: Arc<TelegramProvider>,
    events: LiveHub,
    mut shutdown: Shutdown,
) {
    let ctx = PollerContext {
        pool,
        provider,
        events,
    };
    while !ctx.pool.is_closed() && !shutdown.is_triggered() {
        let _ = ctx.provider.ensure_identity().await;
        if let Some(delay) = poll_step(&ctx, &mut shutdown).await
            && shutdown.sleep(delay).await
        {
            break;
        }
    }
}

async fn poll_step(ctx: &PollerContext, shutdown: &mut Shutdown) -> Option<Duration> {
    match poll_once(ctx, shutdown).await {
        Ok(true) => None,
        Ok(false) => Some(Duration::from_secs(1)),
        Err(error) => {
            tracing::warn!(error = %error, "Telegram getUpdates polling cycle failed");
            Some(Duration::from_secs(5))
        }
    }
}

async fn poll_once(ctx: &PollerContext, shutdown: &mut Shutdown) -> Result<bool, String> {
    let Some(base_url) = ctx.provider.endpoint("getUpdates") else {
        return Ok(false);
    };
    let last_id = load_offset(&ctx.pool)
        .await
        .map_err(|err| err.to_string())?;
    let updates = fetch_updates(&ctx.provider, &base_url, last_id, shutdown).await?;
    if updates.is_empty() {
        return Ok(false);
    }
    let highest = process_updates(ctx, last_id, updates).await;
    save_offset(&ctx.pool, highest)
        .await
        .map_err(|err| err.to_string())?;
    Ok(true)
}

async fn fetch_updates(
    provider: &TelegramProvider,
    base_url: &str,
    last_id: i64,
    shutdown: &mut Shutdown,
) -> Result<Vec<Update>, String> {
    let next_offset = last_id.saturating_add(1);
    let url = format!(
        "{base_url}?offset={next_offset}&timeout=20&allowed_updates=%5B%22message%22,%22channel_post%22,%22my_chat_member%22%5D"
    );
    let request = provider.poll_client().get(&url).send();
    let response = tokio::select! {
        fetched = request => fetched.map_err(|err| err.without_url().to_string())?,
        () = shutdown.wait() => return Ok(Vec::new()),
    };
    let bytes = response
        .bytes()
        .await
        .map_err(|err| err.without_url().to_string())?;
    parse_updates(&bytes)
}

type UpdateBatch = Result<Vec<Update>, String>;

fn parse_updates(bytes: &[u8]) -> UpdateBatch {
    let parsed: ApiResponse<Vec<Update>> =
        serde_json::from_slice(bytes).map_err(|err| err.to_string())?;
    if !parsed.ok {
        return Err(parsed
            .description
            .unwrap_or_else(|| String::from("Telegram getUpdates returned ok=false")));
    }
    Ok(parsed.result.unwrap_or_default())
}

async fn process_updates(ctx: &PollerContext, last_id: i64, updates: Vec<Update>) -> i64 {
    let mut highest = last_id;
    for update in updates {
        if update.id > highest {
            highest = update.id;
        }
        handle_update(ctx, update).await;
    }
    highest
}

async fn load_offset(pool: &PgPool) -> Result<i64, sqlx::Error> {
    let existing: Option<i64> =
        sqlx::query_scalar("SELECT last_update_id FROM telegram_bot_state WHERE singleton")
            .fetch_optional(pool)
            .await?;
    Ok(existing.unwrap_or(0))
}

async fn save_offset(pool: &PgPool, update_id: i64) -> Result<(), sqlx::Error> {
    let _ = sqlx::query(
        "INSERT INTO telegram_bot_state (singleton, last_update_id, updated_at)
         VALUES (true, $1, now())
         ON CONFLICT (singleton) DO UPDATE
         SET last_update_id = greatest(telegram_bot_state.last_update_id, EXCLUDED.last_update_id),
             updated_at = now()",
    )
    .bind(update_id)
    .execute(pool)
    .await?;
    Ok(())
}

async fn handle_update(ctx: &PollerContext, update: Update) {
    if let Some(member_event) = update.my_chat_member {
        handle_membership_update(&ctx.pool, &member_event).await;
    }
    if let Some(message) = update.message {
        handle_incoming_message(ctx, &message).await;
    }
    if let Some(post) = update.channel_post {
        handle_incoming_message(ctx, &post).await;
    }
}

async fn handle_membership_update(pool: &PgPool, event: &ChatMemberUpdated) {
    let status = event.new_chat_member.status.as_str();
    if status != "left" && status != "kicked" {
        return;
    }
    if let Err(error) = disable_removed_channels(pool, event.chat.id).await {
        tracing::warn!(error = %error, chat_id = event.chat.id, "disable kicked Telegram channel failed");
    }
}

#[derive(FromRow)]
struct RemovedChannel {
    id: Uuid,
    locale: String,
}

const FIND_REMOVED_CHANNELS: &str = "SELECT c.id, u.locale FROM notification_channels c
     JOIN users u ON u.id = c.owner_user_id
     WHERE c.kind = 'telegram' AND (c.config->>'chat_id')::bigint = $1";

const DISABLE_CHANNEL: &str =
    "UPDATE notification_channels SET enabled = false, last_error = $2, updated_at = now()
     WHERE id = $1";

async fn disable_removed_channels(pool: &PgPool, chat_id: i64) -> Result<(), sqlx::Error> {
    let channels: Vec<RemovedChannel> = sqlx::query_as(FIND_REMOVED_CHANNELS)
        .bind(chat_id)
        .fetch_all(pool)
        .await?;
    for channel in channels {
        let message = bot_removed_error(Locale::from_db(&channel.locale));
        let _ = sqlx::query(DISABLE_CHANNEL)
            .bind(channel.id)
            .bind(message)
            .execute(pool)
            .await?;
    }
    Ok(())
}

const fn bot_removed_error(locale: Locale) -> &'static str {
    match locale {
        Locale::Ru => "Бота убрали из чата",
        Locale::En => "Bot was removed from the chat",
    }
}

enum ParsedCommand<'text> {
    Link(&'text str),
    Help,
    Status,
}

fn parse_command(text: &str) -> Option<ParsedCommand<'_>> {
    let trimmed = text.trim();
    if !trimmed.starts_with('/') {
        return None;
    }
    let mut parts = trimmed.split_whitespace();
    let command = parts.next()?.split('@').next()?;
    match (command, parts.next()) {
        ("/start" | "/link", Some(token)) if !token.is_empty() => Some(ParsedCommand::Link(token)),
        ("/start" | "/help", None) => Some(ParsedCommand::Help),
        ("/status", _) => Some(ParsedCommand::Status),
        _ => None,
    }
}

async fn handle_incoming_message(ctx: &PollerContext, message: &TelegramMessage) {
    let Some(command) = message.text.as_deref().and_then(parse_command) else {
        return;
    };
    match command {
        ParsedCommand::Link(token) => handle_link_command(ctx, message, token).await,
        ParsedCommand::Help => send_help_reply(&ctx.provider, message).await,
        ParsedCommand::Status => {
            if message.chat.kind != "channel" {
                send_chat_status(ctx, message).await;
            }
        }
    }
}

async fn send_reply(
    provider: &TelegramProvider,
    message: &TelegramMessage,
    html: &str,
    locale: Locale,
) {
    let outbound = OutboundHtml {
        chat_id: message.chat.id,
        message_thread_id: message.message_thread_id,
        html,
        locale,
    };
    let _ = provider.send_html(&outbound).await;
}

async fn send_help_reply(provider: &TelegramProvider, message: &TelegramMessage) {
    if message.chat.kind == "private" {
        let locale = message_locale(message);
        let text = match locale {
            Locale::Ru => {
                "Чтобы подключить уведомления, откройте <b>Профиль</b> или настройки пространства и проекта в Unidone и нажмите «Подключить»."
            }
            Locale::En => {
                "To connect notifications, open <b>Profile</b> or your space/project settings in Unidone and click “Connect”."
            }
        };
        send_reply(provider, message, text, locale).await;
    }
}

async fn send_chat_status(ctx: &PollerContext, message: &TelegramMessage) {
    let key = chat_external_key(message);
    let active: i64 = sqlx::query_scalar(COUNT_ACTIVE_CHAT_CHANNELS)
        .bind(key)
        .fetch_one(&ctx.pool)
        .await
        .unwrap_or(0);
    let locale = message_locale(message);
    let reply = format_status_reply(active, locale);
    send_reply(&ctx.provider, message, &reply, locale).await;
}

fn message_locale(message: &TelegramMessage) -> Locale {
    let code = message
        .from
        .as_ref()
        .and_then(|sender| sender.language_code.as_deref());
    Locale::from_accept_language(code)
}

fn format_status_reply(active: i64, locale: Locale) -> String {
    if locale == Locale::En {
        return format_status_reply_en(active);
    }
    if active <= 0 {
        return String::from("Этот чат пока не подключён к Unidone.");
    }
    let rem100 = active.rem_euclid(100);
    let rem10 = active.rem_euclid(10);
    let (verb, noun) = if (11..=14).contains(&rem100) {
        ("подключено", "подписок")
    } else if rem10 == 1 {
        ("подключена", "подписка")
    } else if (2..=4).contains(&rem10) {
        ("подключены", "подписки")
    } else {
        ("подключено", "подписок")
    };
    format!("К этому чату {verb} <b>{active}</b> {noun} Unidone.")
}

fn format_status_reply_en(active: i64) -> String {
    if active <= 0 {
        return String::from("This chat is not connected to Unidone yet.");
    }
    let noun = if active == 1 {
        "subscription"
    } else {
        "subscriptions"
    };
    format!("This chat has <b>{active}</b> active Unidone {noun}.")
}

fn chat_external_key(message: &TelegramMessage) -> String {
    format!(
        "{}:{}",
        message.chat.id,
        message.message_thread_id.unwrap_or(0)
    )
}

async fn handle_link_command(ctx: &PollerContext, message: &TelegramMessage, token: &str) {
    let fallback = message_locale(message);
    let reply = match redeem_link_token(ctx, message, token).await {
        Ok(confirmation) => Some(confirmation),
        Err(LinkRejection::NotFound) => not_found_reply(message, token, fallback),
        Err(LinkRejection::WrongChatType(expected, locale)) => {
            Some(wrong_chat_hint(expected, locale))
        }
        Err(LinkRejection::Storage(error)) => {
            tracing::error!(error = %error, "redeem Telegram link token failed");
            Some(storage_error_reply(fallback))
        }
    };
    if let Some(html) = reply {
        send_reply(&ctx.provider, message, &html, fallback).await;
    }
}

fn storage_error_reply(locale: Locale) -> String {
    match locale {
        Locale::Ru => String::from("Не получилось подключить чат. Попробуйте ещё раз чуть позже."),
        Locale::En => String::from("Could not connect this chat. Please try again later."),
    }
}

fn not_found_reply(message: &TelegramMessage, token: &str, locale: Locale) -> Option<String> {
    (message.chat.kind == "private" || token.starts_with("tg_")).then(|| match locale {
        Locale::Ru => {
            String::from("Код не найден или уже истёк. Создайте новый в настройках Unidone.")
        }
        Locale::En => {
            String::from("Code not found or expired. Generate a new one in Unidone settings.")
        }
    })
}

enum LinkRejection {
    NotFound,
    WrongChatType(LinkTargetKind, Locale),
    Storage(sqlx::Error),
}

async fn redeem_link_token(
    ctx: &PollerContext,
    message: &TelegramMessage,
    token: &str,
) -> Result<String, LinkRejection> {
    let mut tx = ctx.pool.begin().await.map_err(LinkRejection::Storage)?;
    let pending = lock_pending_link(&mut tx, token).await?;
    verify_target_chat(&pending, &message.chat.kind)?;
    consume_link(&mut tx, pending.id).await?;
    upsert_telegram_channel(&mut tx, &pending, message)
        .await
        .map_err(LinkRejection::Storage)?;
    let confirmation = load_linked_confirmation(&mut tx, &pending)
        .await
        .map_err(LinkRejection::Storage)?;
    tx.commit().await.map_err(LinkRejection::Storage)?;
    notify_linked(&ctx.events, &pending);
    Ok(confirmation)
}

async fn lock_pending_link(
    tx: &mut Transaction<'_, Postgres>,
    token: &str,
) -> Result<PendingLink, LinkRejection> {
    let digest = Sha256::digest(token.trim().as_bytes());
    sqlx::query_as::<_, PendingLink>(LOCK_LINK_SQL)
        .bind(digest.as_slice())
        .fetch_optional(&mut **tx)
        .await
        .map_err(LinkRejection::Storage)?
        .ok_or(LinkRejection::NotFound)
}

fn verify_target_chat(pending: &PendingLink, chat_type: &str) -> Result<(), LinkRejection> {
    let expected = LinkTargetKind::parse(&pending.target_kind).unwrap_or(LinkTargetKind::Private);
    if !chat_matches_target(chat_type, expected) {
        return Err(LinkRejection::WrongChatType(
            expected,
            Locale::from_db(&pending.owner_locale),
        ));
    }
    Ok(())
}

async fn consume_link(
    tx: &mut Transaction<'_, Postgres>,
    link_id: Uuid,
) -> Result<(), LinkRejection> {
    let _ = sqlx::query("UPDATE channel_link_tokens SET consumed_at = now() WHERE id = $1")
        .bind(link_id)
        .execute(&mut **tx)
        .await
        .map_err(LinkRejection::Storage)?;
    Ok(())
}

fn notify_linked(events: &LiveHub, pending: &PendingLink) {
    if let Some(space_id) = pending.space_id {
        events.space_changed(space_id);
        if let Some(project_id) = pending.project_id {
            events.project_changed(space_id, project_id);
        }
    } else {
        events.inbox_changed(pending.owner_user_id);
    }
}

async fn upsert_telegram_channel(
    tx: &mut Transaction<'_, Postgres>,
    pending: &PendingLink,
    message: &TelegramMessage,
) -> Result<(), sqlx::Error> {
    let mut statement = sqlx::query(upsert_sql(pending)).bind(pending.owner_user_id);
    match (pending.space_id, pending.project_id) {
        (Some(space_id), Some(project_id)) => statement = statement.bind(space_id).bind(project_id),
        (Some(space_id), None) => statement = statement.bind(space_id),
        (None, _) => {}
    }
    let locale = Locale::from_db(&pending.owner_locale);
    let _ = statement
        .bind(build_chat_label(
            &message.chat,
            message.message_thread_id,
            locale,
        ))
        .bind(build_config_json(message))
        .bind(chat_external_key(message))
        .execute(&mut **tx)
        .await?;
    Ok(())
}

fn build_config_json(message: &TelegramMessage) -> serde_json::Value {
    let config = ChannelConfig::Telegram {
        chat_id: message.chat.id,
        chat_type: message.chat.kind.clone(),
        chat_title: message.chat.title.clone(),
        chat_username: message.chat.username.clone(),
        message_thread_id: message.message_thread_id,
    };
    serde_json::to_value(config).unwrap_or_default()
}

const fn upsert_sql(pending: &PendingLink) -> &'static str {
    if pending.project_id.is_some() {
        UPSERT_PROJECT_CHANNEL
    } else if pending.space_id.is_some() {
        UPSERT_SPACE_CHANNEL
    } else {
        UPSERT_PERSONAL_CHANNEL
    }
}

async fn load_linked_confirmation(
    tx: &mut Transaction<'_, Postgres>,
    pending: &PendingLink,
) -> Result<String, sqlx::Error> {
    let locale = Locale::from_db(&pending.owner_locale);
    if let Some(name) = load_project_name(tx, pending.project_id).await? {
        return Ok(format_project_confirmation(&name, locale));
    }
    if let Some(name) = load_space_name(tx, pending.space_id).await? {
        return Ok(format_space_confirmation(&name, locale));
    }
    Ok(String::from(match locale {
        Locale::Ru => {
            "<b>Личные уведомления подключены</b>\nСюда будут приходить входящие, сроки и напоминания из Unidone."
        }
        Locale::En => {
            "<b>Personal notifications connected</b>\nInbox alerts, deadlines, and reminders from Unidone will arrive here."
        }
    }))
}

fn format_project_confirmation(name: &str, locale: Locale) -> String {
    match locale {
        Locale::Ru => format_scope_confirmation("Подключён проект", name, "События проекта"),
        Locale::En => format!(
            "<b>Project “{}” connected</b>\nProject events will arrive in this chat.",
            escape_html(name)
        ),
    }
}

fn format_space_confirmation(name: &str, locale: Locale) -> String {
    match locale {
        Locale::Ru => {
            format_scope_confirmation("Подключено пространство", name, "События пространства")
        }
        Locale::En => format!(
            "<b>Space “{}” connected</b>\nSpace events will arrive in this chat.",
            escape_html(name)
        ),
    }
}

async fn load_project_name(
    tx: &mut Transaction<'_, Postgres>,
    id: Option<Uuid>,
) -> Result<Option<String>, sqlx::Error> {
    match id {
        Some(project_id) => {
            fetch_name(tx, "SELECT name FROM projects WHERE id = $1", project_id).await
        }
        None => Ok(None),
    }
}

async fn load_space_name(
    tx: &mut Transaction<'_, Postgres>,
    id: Option<Uuid>,
) -> Result<Option<String>, sqlx::Error> {
    match id {
        Some(space_id) => fetch_name(tx, "SELECT name FROM spaces WHERE id = $1", space_id).await,
        None => Ok(None),
    }
}

fn format_scope_confirmation(heading: &str, name: &str, subject: &str) -> String {
    format!(
        "<b>{heading} «{}»</b>\n{subject} будут приходить в этот чат.",
        escape_html(name)
    )
}

async fn fetch_name(
    tx: &mut Transaction<'_, Postgres>,
    query: &'static str,
    id: Uuid,
) -> Result<Option<String>, sqlx::Error> {
    sqlx::query_scalar::<_, String>(query)
        .bind(id)
        .fetch_optional(&mut **tx)
        .await
}

fn chat_matches_target(chat_type: &str, target: LinkTargetKind) -> bool {
    match target {
        LinkTargetKind::Private => chat_type == "private",
        LinkTargetKind::Group => chat_type == "group" || chat_type == "supergroup",
        LinkTargetKind::Channel => chat_type == "channel",
    }
}

fn wrong_chat_hint(expected: LinkTargetKind, locale: Locale) -> String {
    match (locale, expected) {
        (Locale::Ru, LinkTargetKind::Private) => {
            String::from("Этот код для лички с ботом. Отправьте его в личном диалоге.")
        }
        (Locale::En, LinkTargetKind::Private) => {
            String::from("This code is for a direct message with the bot. Send it in a DM.")
        }
        (Locale::Ru, LinkTargetKind::Group) => String::from(
            "Этот код для группы. Отправьте его в нужном групповом чате или ветке форума.",
        ),
        (Locale::En, LinkTargetKind::Group) => {
            String::from("This code is for a group. Send it in the target group chat or topic.")
        }
        (Locale::Ru, LinkTargetKind::Channel) => String::from(
            "Этот код для Telegram-канала. Добавьте бота администратором и опубликуйте команду в канале.",
        ),
        (Locale::En, LinkTargetKind::Channel) => String::from(
            "This code is for a Telegram channel. Add the bot as an admin and post the command in the channel.",
        ),
    }
}

const fn topic_word(locale: Locale) -> &'static str {
    match locale {
        Locale::Ru => "тема",
        Locale::En => "topic",
    }
}

fn build_chat_label(chat: &TelegramChat, thread_id: Option<i64>, locale: Locale) -> String {
    let base = chat
        .title
        .as_deref()
        .or(chat.username.as_deref())
        .or(chat.first_name.as_deref())
        .unwrap_or("Telegram");
    let full = match (
        chat.title.is_none(),
        chat.first_name.as_deref(),
        chat.last_name.as_deref(),
    ) {
        (true, Some(first), Some(last)) => format!("{first} {last}"),
        _ => base.to_owned(),
    };
    let decorated = thread_id.map_or_else(
        || full.clone(),
        |topic| format!("{full} · {} #{topic}", topic_word(locale)),
    );
    sanitize_label(&decorated)
}

fn sanitize_label(raw: &str) -> String {
    let clean: String = raw
        .chars()
        .filter(|character| !character.is_control())
        .take(120)
        .collect();
    let trimmed = clean.trim();
    if trimmed.is_empty() {
        String::from("Telegram")
    } else {
        trimmed.to_owned()
    }
}

const COUNT_ACTIVE_CHAT_CHANNELS: &str = "SELECT count(*) FROM notification_channels
     WHERE kind = 'telegram' AND external_key = $1 AND enabled";

const LOCK_LINK_SQL: &str = "SELECT t.id, t.owner_user_id, u.locale AS owner_locale, t.space_id, t.project_id, t.target_kind
     FROM channel_link_tokens t
     JOIN users u ON u.id = t.owner_user_id
     WHERE t.kind = 'telegram'
       AND t.token_hash = $1
       AND t.consumed_at IS NULL
       AND t.expires_at > now()
     FOR UPDATE OF t";

const UPSERT_PROJECT_CHANNEL: &str = "INSERT INTO notification_channels
     (kind, owner_user_id, space_id, project_id, label, enabled, config, external_key)
     VALUES ('telegram', $1, $2, $3, $4, true, $5, $6)
     ON CONFLICT (project_id, kind, external_key) WHERE project_id IS NOT NULL
     DO UPDATE SET label = EXCLUDED.label, config = EXCLUDED.config,
                   enabled = true, last_error = NULL, updated_at = now()";

const UPSERT_SPACE_CHANNEL: &str = "INSERT INTO notification_channels
     (kind, owner_user_id, space_id, project_id, label, enabled, config, external_key)
     VALUES ('telegram', $1, $2, NULL, $3, true, $4, $5)
     ON CONFLICT (space_id, kind, external_key) WHERE space_id IS NOT NULL AND project_id IS NULL
     DO UPDATE SET label = EXCLUDED.label, config = EXCLUDED.config,
                   enabled = true, last_error = NULL, updated_at = now()";

const UPSERT_PERSONAL_CHANNEL: &str = "INSERT INTO notification_channels
     (kind, owner_user_id, space_id, project_id, label, enabled, config, external_key)
     VALUES ('telegram', $1, NULL, NULL, $2, true, $3, $4)
     ON CONFLICT (owner_user_id, kind, external_key) WHERE space_id IS NULL
     DO UPDATE SET label = EXCLUDED.label, config = EXCLUDED.config,
                   enabled = true, last_error = NULL, updated_at = now()";

#[cfg(test)]
mod tests {
    use super::{
        ParsedCommand, UPSERT_PERSONAL_CHANNEL, UPSERT_PROJECT_CHANNEL, UPSERT_SPACE_CHANNEL,
        format_status_reply, parse_command,
    };

    #[test]
    fn parses_link_commands() {
        let start = parse_command("/start tg_abc123");
        assert!(
            matches!(start, Some(ParsedCommand::Link("tg_abc123"))),
            "start"
        );
        let link = parse_command("/link@unidone_bot tg_abc123");
        assert!(
            matches!(link, Some(ParsedCommand::Link("tg_abc123"))),
            "link"
        );
    }

    #[test]
    fn parses_help_status_and_ignores_text() {
        assert!(
            matches!(parse_command("/start"), Some(ParsedCommand::Help)),
            "help"
        );
        let status = parse_command("/status@unidone_bot");
        assert!(matches!(status, Some(ParsedCommand::Status)), "status");
        assert!(parse_command("hello world").is_none(), "plain text");
    }

    #[test]
    fn upsert_queries_bind_contiguous_parameters() {
        for (name, sql, expected) in [
            ("personal", UPSERT_PERSONAL_CHANNEL, 4_usize),
            ("space", UPSERT_SPACE_CHANNEL, 5_usize),
            ("project", UPSERT_PROJECT_CHANNEL, 6_usize),
        ] {
            for idx in 1..=expected {
                assert!(sql.contains(&format!("${idx}")), "{name} missing ${idx}");
            }
            let extra = expected.saturating_add(1);
            assert!(
                !sql.contains(&format!("${extra}")),
                "{name} has unexpected placeholder ${extra}"
            );
        }
    }

    #[test]
    fn formats_russian_subscription_pluralization() {
        use crate::domain::locale::Locale;
        for (count, expected) in [
            (0, "Этот чат пока не подключён к Unidone."),
            (1, "К этому чату подключена <b>1</b> подписка Unidone."),
            (2, "К этому чату подключены <b>2</b> подписки Unidone."),
            (5, "К этому чату подключено <b>5</b> подписок Unidone."),
            (11, "К этому чату подключено <b>11</b> подписок Unidone."),
            (21, "К этому чату подключена <b>21</b> подписка Unidone."),
        ] {
            assert_eq!(
                format_status_reply(count, Locale::Ru),
                expected,
                "ru count={count}"
            );
        }
    }

    #[test]
    fn formats_english_subscription_pluralization() {
        use crate::domain::locale::Locale;
        for (count, expected) in [
            (0, "This chat is not connected to Unidone yet."),
            (1, "This chat has <b>1</b> active Unidone subscription."),
            (3, "This chat has <b>3</b> active Unidone subscriptions."),
        ] {
            assert_eq!(
                format_status_reply(count, Locale::En),
                expected,
                "en count={count}"
            );
        }
    }
}
