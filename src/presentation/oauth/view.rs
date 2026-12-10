use crate::{
    application::{
        auth::{AccountSummary, ServiceAccount},
        oauth::MANAGE,
    },
    domain::locale::Locale,
};
use axum::response::Html;
use std::fmt::Write as _;

pub(super) enum BotAccess {
    Denied,
    Allowed(Vec<ServiceAccount>),
}

pub(super) struct ConsentPage<'page> {
    pub client_name: &'page str,
    pub client_id: &'page str,
    pub callback: &'page str,
    pub scope: &'page str,
    pub account: Option<&'page AccountSummary>,
    pub bots: &'page BotAccess,
    pub error: &'page str,
    pub locale: Locale,
}

struct Copy {
    title: &'static str,
    intro: &'static str,
    management: &'static str,
    footer_note: &'static str,
    scope_label: &'static str,
    callback_label: &'static str,
    client_label: &'static str,
    login_label: &'static str,
    password_label: &'static str,
    signed_in_as: &'static str,
    picker_legend: &'static str,
    personal_desc: &'static str,
    bot_desc: &'static str,
    agent_hint: &'static str,
    approve_buttons: &'static str,
    login_buttons: &'static str,
}

const RU_COPY: Copy = Copy {
    title: "Доступ к Unidone",
    intro: "Приложение сможет видеть доступные аккаунту пространства, проекты и участников, читать, создавать и изменять задачи в пределах его прав.",
    management: " Оно также сможет управлять пространствами, проектами, участниками и их ролями, досками, колонками, комментариями и файлами и удалять данные в пределах прав выбранного аккаунта. Оно получит доступ к входящим, отметкам прочтения, напоминаниям и подпискам на уведомления выбранного аккаунта.",
    footer_note: "Доступ сохранится после закрытия браузера и его можно отозвать в профиле.",
    scope_label: "Разрешения",
    callback_label: "Адрес возврата",
    client_label: "Идентификатор приложения",
    login_label: "Логин",
    password_label: "Пароль",
    signed_in_as: "Вы вошли как",
    picker_legend: "От какого аккаунта подключить?",
    personal_desc: "Личный аккаунт · ваши права и входящие",
    bot_desc: "ИИ-агент · работает только в своих проектах, вы получаете уведомления о его действиях",
    agent_hint: "<p class=\"agent-hint\">Нужен отдельный ИИ-агент? <a href=\"/account/connections\" target=\"_blank\" rel=\"noopener\">Создайте его в профиле</a> и обновите эту страницу.</p>",
    approve_buttons: "<button type=\"submit\" class=\"primary\" name=\"action\" value=\"allow\">Разрешить доступ</button><button type=\"submit\" name=\"action\" value=\"deny\" formnovalidate>Отказать</button>",
    login_buttons: "<button type=\"submit\" class=\"primary\" name=\"action\" value=\"signin\">Войти и выбрать аккаунт</button><button type=\"submit\" name=\"action\" value=\"deny\" formnovalidate>Отказать</button>",
};

const EN_COPY: Copy = Copy {
    title: "Authorize Unidone",
    intro: "This application will see spaces, projects, and members accessible to the account, and read, create, and update tasks within its permissions.",
    management: " It will also be able to manage spaces, projects, members and roles, boards, columns, comments, and files, and delete data within the selected account's permissions. It will have access to the account's inbox, read markers, reminders, and notification preferences.",
    footer_note: "Access remains active after closing the browser and can be revoked anytime in your profile.",
    scope_label: "Scopes",
    callback_label: "Redirect URI",
    client_label: "Client ID",
    login_label: "Login",
    password_label: "Password",
    signed_in_as: "Signed in as",
    picker_legend: "Which account should connect?",
    personal_desc: "Personal account · your permissions and inbox",
    bot_desc: "AI agent · limited to its own projects, you receive notifications about its activity",
    agent_hint: "<p class=\"agent-hint\">Need a dedicated AI agent? <a href=\"/account/connections\" target=\"_blank\" rel=\"noopener\">Create one in Profile</a> and refresh this page.</p>",
    approve_buttons: "<button type=\"submit\" class=\"primary\" name=\"action\" value=\"allow\">Allow access</button><button type=\"submit\" name=\"action\" value=\"deny\" formnovalidate>Deny</button>",
    login_buttons: "<button type=\"submit\" class=\"primary\" name=\"action\" value=\"signin\">Sign in &amp; choose account</button><button type=\"submit\" name=\"action\" value=\"deny\" formnovalidate>Deny</button>",
};

const fn copy_for(locale: Locale) -> &'static Copy {
    match locale {
        Locale::Ru => &RU_COPY,
        Locale::En => &EN_COPY,
    }
}

pub(super) fn render(page: &ConsentPage<'_>) -> Html<String> {
    let copy = copy_for(page.locale);
    let (fields, buttons) = page.account.map_or_else(
        || (login_fields(copy), copy.login_buttons),
        |user| (account_fields(user, page.bots, copy), copy.approve_buttons),
    );
    render_consent_html(page, copy, &fields, buttons)
}

#[expect(
    clippy::too_many_lines,
    reason = "Populates all named placeholders in the localized consent HTML template"
)]
fn render_consent_html(
    page: &ConsentPage<'_>,
    copy: &Copy,
    fields: &str,
    buttons: &str,
) -> Html<String> {
    let management = if has_management(page.scope) {
        copy.management
    } else {
        ""
    };
    Html(format!(
        include_str!("consent.html"),
        lang = page.locale.as_str(),
        title = copy.title,
        heading = format_heading(page.client_name, page.locale),
        intro = copy.intro,
        management = management,
        footer_note = copy.footer_note,
        scope_label = copy.scope_label,
        callback_label = copy.callback_label,
        client_label = copy.client_label,
        client = escape(page.client_id),
        callback = escape(page.callback),
        scope = page.scope,
        fields = fields,
        buttons = buttons,
        error = page.error,
    ))
}

fn format_heading(client_name: &str, locale: Locale) -> String {
    let safe = escape(client_name);
    match locale {
        Locale::Ru => format!("Подключить {safe} к Unidone?"),
        Locale::En => format!("Connect {safe} to Unidone?"),
    }
}

fn login_fields(copy: &Copy) -> String {
    format!(
        include_str!("login.html"),
        login_label = copy.login_label,
        password_label = copy.password_label,
    )
}

fn has_management(scope: &str) -> bool {
    scope
        .split_ascii_whitespace()
        .any(|permission| permission == MANAGE)
}

fn account_fields(user: &AccountSummary, bots: &BotAccess, copy: &Copy) -> String {
    let mut html = format!(
        "<input type=\"hidden\" name=\"account_id\" value=\"{}\">",
        user.id
    );
    match bots {
        BotAccess::Denied => append_single_account(&mut html, user, copy),
        BotAccess::Allowed(active) => {
            if active.is_empty() {
                append_single_account(&mut html, user, copy);
            } else {
                append_account_picker(&mut html, user, active, copy);
            }
            html.push_str(copy.agent_hint);
        }
    }
    html
}

fn append_single_account(html: &mut String, user: &AccountSummary, copy: &Copy) {
    let _ = write!(
        html,
        "<div class=\"meta\"><div class=\"meta-row\"><span class=\"meta-label\">{}</span><div><strong>{}</strong> <span class=\"account-login\">@{}</span></div></div></div>",
        copy.signed_in_as,
        escape(&user.name),
        escape(&user.login),
    );
}

fn append_account_picker(
    html: &mut String,
    user: &AccountSummary,
    bots: &[ServiceAccount],
    copy: &Copy,
) {
    let _ = write!(
        html,
        "<fieldset class=\"accounts\"><legend>{}</legend><label class=\"account-choice\"><input type=\"radio\" name=\"grant_account_id\" value=\"{}\" checked><span><span class=\"account-title\">{} <span class=\"account-login\">@{}</span></span><span class=\"account-desc\">{}</span></span></label>",
        copy.picker_legend,
        user.id,
        escape(&user.name),
        escape(&user.login),
        copy.personal_desc,
    );
    for bot in bots {
        let _ = write!(
            html,
            "<label class=\"account-choice\"><input type=\"radio\" name=\"grant_account_id\" value=\"{}\"><span><span class=\"account-title\">{} <span class=\"ai-badge\">AI</span> <span class=\"account-login\">@{}</span></span><span class=\"account-desc\">{}</span></span></label>",
            bot.id,
            escape(&bot.name),
            escape(&bot.login),
            copy.bot_desc,
        );
    }
    html.push_str("</fieldset>");
}

fn escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}
