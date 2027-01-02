use super::{
    rate_limit::{AuthRateLimiter, ClientIp},
    session::{
        CurrentAccount, clear_cookie, locale_from_headers, session_cookie, set_cookie,
        user_agent_from_headers,
    },
};
use crate::presentation::http::extract::{Input, Path};
use crate::presentation::problem::Problem;
use crate::{
    UserProfile,
    application::{
        auth::{
            AcceptedInvite, AccountSummary, ActiveSession, Auth, AuthError, BotTokenMode,
            CreateInvite, CreateServiceAccount, InvitePreview, InviteProjectDraft, IssueBotToken,
            IssuedInvite, IssuedServiceAccount, LoginAvailability, PasswordChange,
            PasswordResetPreview, PersonalToken, ProfileUpdate, RegisterAccount,
            RegistrationInvite, RegistrationStatus, ServiceAccount, SessionRevocation,
        },
        field::{Field, specified},
    },
    domain::locale::Locale,
};
use axum::{
    Extension, Json,
    extract::{FromRequestParts, Query, State},
    http::{HeaderMap, StatusCode, header, request::Parts},
    response::{IntoResponse, Response},
};
use serde::{Deserialize, Serialize};
use std::{convert::Infallible, future::ready};
use uuid::Uuid;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Registration {
    name: String,
    login: String,
    password: String,
    avatar_url: Option<String>,
    email: Option<String>,
    invite_code: Option<String>,
    locale: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Credentials {
    login: String,
    password: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct InviteProjectInput {
    project_id: Uuid,
    role: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct InviteDraft {
    label: String,
    max_uses: Option<i32>,
    expires_in_hours: Option<u32>,
    space_id: Option<Uuid>,
    space_role: Option<String>,
    #[serde(default)]
    projects: Vec<InviteProjectInput>,
}

#[derive(Deserialize)]
pub(super) struct InviteListQuery {
    space_id: Option<Uuid>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct InviteCodeInput {
    code: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct BotDraft {
    name: String,
    login: String,
    token_name: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct BotTokenDraft {
    name: String,
    #[serde(default)]
    revoke_existing: bool,
}

#[derive(Deserialize)]
pub(super) struct LoginQuery {
    login: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct ResetRequestInput {
    email: String,
    locale: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct ResetTokenInput {
    token: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct ResetPasswordInput {
    token: String,
    new_password: String,
}

#[derive(Serialize)]
pub(super) struct Account {
    id: Uuid,
    name: String,
    login: String,
    avatar_url: Option<String>,
    email: Option<String>,
    locale: Locale,
    is_admin: bool,
}

impl From<AccountSummary> for Account {
    fn from(account: AccountSummary) -> Self {
        Self {
            id: account.id,
            name: account.name,
            login: account.login,
            avatar_url: account.avatar_url,
            email: account.email,
            locale: account.locale,
            is_admin: account.is_admin,
        }
    }
}

pub(super) async fn request_password_reset(
    State(auth): State<Auth>,
    Extension(limiter): Extension<AuthRateLimiter>,
    client: Option<Extension<ClientIp>>,
    Input(input): Input<ResetRequestInput>,
) -> Result<Response, Problem> {
    let ip = client.as_ref().and_then(|ext| ext.0.0.as_deref());
    if let Some(limited) = limiter.check_password_reset(ip, &input.email) {
        return Ok(limited);
    }
    let preferred_locale = input
        .locale
        .as_deref()
        .map(parse_locale_field)
        .transpose()?;
    auth.request_password_reset(&input.email, preferred_locale)
        .await?;
    Ok(StatusCode::ACCEPTED.into_response())
}

pub(super) async fn preview_password_reset(
    State(auth): State<Auth>,
    Input(input): Input<ResetTokenInput>,
) -> Result<Json<PasswordResetPreview>, Problem> {
    Ok(Json(auth.preview_password_reset(&input.token).await?))
}

pub(super) async fn complete_password_reset(
    State(auth): State<Auth>,
    Input(input): Input<ResetPasswordInput>,
) -> Result<StatusCode, Problem> {
    auth.complete_password_reset(&input.token, input.new_password)
        .await?;
    Ok(StatusCode::NO_CONTENT)
}

pub(super) async fn registration_status(
    State(auth): State<Auth>,
) -> Result<Json<RegistrationStatus>, Problem> {
    Ok(Json(auth.registration_status().await?))
}

pub(super) async fn register(
    State(auth): State<Auth>,
    headers: HeaderMap,
    Input(input): Input<Registration>,
) -> Result<impl IntoResponse, Problem> {
    let locale = parse_registration_locale(input.locale.as_deref(), &headers)?;
    let profile = UserProfile {
        name: input.name,
        login: input.login,
        avatar_url: input.avatar_url,
        email: input.email,
    };
    let request = RegisterAccount {
        profile,
        password: input.password,
        invite_code: input.invite_code,
        locale,
    };
    let user = auth.register(request).await?;
    Ok((StatusCode::CREATED, Json(Account::from(user))))
}

fn parse_registration_locale(raw: Option<&str>, headers: &HeaderMap) -> Result<Locale, Problem> {
    raw.map_or_else(|| Ok(locale_from_headers(headers)), parse_locale_field)
}

fn parse_locale_field(raw: &str) -> Result<Locale, Problem> {
    Locale::parse(raw).ok_or_else(|| {
        Problem::new(
            StatusCode::UNPROCESSABLE_ENTITY,
            "invalid_locale",
            "Choose a supported language: ru or en.",
        )
        .with("field", "locale")
    })
}

pub(super) struct ClientMeta {
    ip: Option<String>,
    user_agent: Option<String>,
}

impl<S: Send + Sync> FromRequestParts<S> for ClientMeta {
    type Rejection = Infallible;

    fn from_request_parts(
        parts: &mut Parts,
        _state: &S,
    ) -> impl Future<Output = Result<Self, Self::Rejection>> + Send {
        let ip = parts
            .extensions
            .get::<ClientIp>()
            .and_then(|ext| ext.0.clone());
        let user_agent = user_agent_from_headers(&parts.headers).map(str::to_owned);
        ready(Ok(Self { ip, user_agent }))
    }
}

pub(super) async fn login(
    State(auth): State<Auth>,
    Extension(limiter): Extension<AuthRateLimiter>,
    meta: ClientMeta,
    Input(input): Input<Credentials>,
) -> Result<Response, AuthError> {
    if let Some(limited) = limiter.check_login(meta.ip.as_deref(), &input.login) {
        return Ok(limited);
    }
    let (user, token) = auth
        .login(&input.login, input.password, meta.user_agent.as_deref())
        .await?;
    let cookie = set_cookie(&token, auth.session_ttl());
    Ok(([(header::SET_COOKIE, cookie)], Json(Account::from(user))).into_response())
}

pub(super) async fn session(CurrentAccount(user): CurrentAccount) -> Json<Account> {
    Json(Account::from(user))
}

pub(super) async fn logout(
    State(auth): State<Auth>,
    _actor: CurrentAccount,
    headers: HeaderMap,
) -> Result<impl IntoResponse, Problem> {
    let token = session_cookie(&headers).ok_or_else(Problem::session_required)?;
    let endpoints = [
        "x-unidone-push-endpoint",
        "x-unidone-previous-push-endpoint",
    ]
    .into_iter()
    .filter_map(|name| headers.get(name)?.to_str().ok().map(str::to_owned))
    .collect::<Vec<_>>();
    auth.logout(token, &endpoints).await?;
    Ok((
        StatusCode::NO_CONTENT,
        [(header::SET_COOKIE, clear_cookie())],
    ))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct NameInput {
    name: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct ProfilePatch {
    name: Option<String>,
    locale: Option<String>,
    #[serde(default, deserialize_with = "specified")]
    email: Field<Option<String>>,
}

pub(super) async fn update_profile(
    State(auth): State<Auth>,
    CurrentAccount(user): CurrentAccount,
    Input(input): Input<ProfilePatch>,
) -> Result<Json<Account>, Problem> {
    let locale = input
        .locale
        .as_deref()
        .map(parse_locale_field)
        .transpose()?;
    if input.name.is_none() && locale.is_none() && matches!(input.email, Field::Keep) {
        return Err(empty_profile_patch());
    }
    let update = ProfileUpdate {
        name: input.name.as_deref(),
        locale,
        email: input.email,
    };
    Ok(Json(auth.update_profile(user.id, update).await?.into()))
}

fn empty_profile_patch() -> Problem {
    Problem::new(
        StatusCode::UNPROCESSABLE_ENTITY,
        "invalid_profile",
        "Provide a name, email, or locale to update.",
    )
}

pub(super) async fn list_sessions(
    State(auth): State<Auth>,
    CurrentAccount(user): CurrentAccount,
    headers: HeaderMap,
) -> Result<Json<Vec<ActiveSession>>, Problem> {
    let token = session_cookie(&headers).ok_or_else(Problem::session_required)?;
    Ok(Json(auth.list_sessions(user.id, token).await?))
}

pub(super) async fn revoke_other_sessions(
    State(auth): State<Auth>,
    CurrentAccount(user): CurrentAccount,
    headers: HeaderMap,
) -> Result<StatusCode, Problem> {
    let token = session_cookie(&headers).ok_or_else(Problem::session_required)?;
    auth.revoke_other_sessions(user.id, token).await?;
    Ok(StatusCode::NO_CONTENT)
}

pub(super) async fn revoke_session(
    State(auth): State<Auth>,
    CurrentAccount(user): CurrentAccount,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
) -> Result<Response, Problem> {
    let token = session_cookie(&headers).ok_or_else(Problem::session_required)?;
    let outcome = auth.revoke_session(user.id, id, token).await?;
    if outcome == SessionRevocation::Current {
        return Ok((
            StatusCode::NO_CONTENT,
            [(header::SET_COOKIE, clear_cookie())],
        )
            .into_response());
    }
    Ok(StatusCode::NO_CONTENT.into_response())
}

pub(super) async fn change_password(
    State(auth): State<Auth>,
    CurrentAccount(user): CurrentAccount,
    headers: HeaderMap,
    Input(input): Input<PasswordChange>,
) -> Result<StatusCode, Problem> {
    let session = session_cookie(&headers).ok_or_else(Problem::session_required)?;
    auth.change_password(&user, session, input).await?;
    Ok(StatusCode::NO_CONTENT)
}

pub(super) async fn tokens(
    State(auth): State<Auth>,
    CurrentAccount(user): CurrentAccount,
) -> Result<Json<Vec<PersonalToken>>, Problem> {
    Ok(Json(auth.tokens(user.id).await?))
}

pub(super) async fn issue_token(
    State(auth): State<Auth>,
    CurrentAccount(user): CurrentAccount,
    Input(draft): Input<NameInput>,
) -> Result<impl IntoResponse, Problem> {
    Ok((
        StatusCode::CREATED,
        Json(auth.issue_token(user.id, &draft.name).await?),
    ))
}

pub(super) async fn revoke_token(
    State(auth): State<Auth>,
    CurrentAccount(user): CurrentAccount,
    Path(id): Path<Uuid>,
) -> Result<StatusCode, Problem> {
    auth.revoke_token(user.id, id).await?;
    Ok(StatusCode::NO_CONTENT)
}

pub(super) async fn list_invites(
    State(auth): State<Auth>,
    CurrentAccount(user): CurrentAccount,
    Query(query): Query<InviteListQuery>,
) -> Result<Json<Vec<RegistrationInvite>>, Problem> {
    Ok(Json(auth.list_invites(user.id, query.space_id).await?))
}

pub(super) async fn create_invite(
    State(auth): State<Auth>,
    CurrentAccount(user): CurrentAccount,
    Input(draft): Input<InviteDraft>,
) -> Result<(StatusCode, Json<IssuedInvite>), Problem> {
    let issued = auth.create_invite(user.id, draft.into_command()).await?;
    Ok((StatusCode::CREATED, Json(issued)))
}

impl InviteDraft {
    fn into_command(self) -> CreateInvite {
        let projects = self
            .projects
            .into_iter()
            .map(|project| InviteProjectDraft {
                project_id: project.project_id,
                role: project.role,
            })
            .collect();
        CreateInvite {
            label: self.label,
            max_uses: self.max_uses,
            expires_in_hours: self.expires_in_hours,
            space_id: self.space_id,
            space_role: self.space_role,
            projects,
        }
    }
}

pub(super) async fn revoke_invite(
    State(auth): State<Auth>,
    CurrentAccount(user): CurrentAccount,
    Path(id): Path<Uuid>,
) -> Result<StatusCode, Problem> {
    auth.revoke_invite(user.id, id).await?;
    Ok(StatusCode::NO_CONTENT)
}

pub(super) async fn preview_invite(
    State(auth): State<Auth>,
    Input(input): Input<InviteCodeInput>,
) -> Result<Json<InvitePreview>, Problem> {
    Ok(Json(auth.preview_invite(&input.code).await?))
}

pub(super) async fn accept_invite(
    State(auth): State<Auth>,
    CurrentAccount(user): CurrentAccount,
    Input(input): Input<InviteCodeInput>,
) -> Result<Json<AcceptedInvite>, Problem> {
    Ok(Json(auth.accept_invite(user.id, &input.code).await?))
}

pub(super) async fn list_bots(
    State(auth): State<Auth>,
    CurrentAccount(user): CurrentAccount,
) -> Result<Json<Vec<ServiceAccount>>, Problem> {
    Ok(Json(auth.list_bots(user.id).await?))
}

pub(super) async fn check_bot_login(
    State(auth): State<Auth>,
    CurrentAccount(user): CurrentAccount,
    Query(query): Query<LoginQuery>,
) -> Result<Json<LoginAvailability>, Problem> {
    Ok(Json(auth.check_bot_login(user.id, &query.login).await?))
}

pub(super) async fn create_bot(
    State(auth): State<Auth>,
    CurrentAccount(user): CurrentAccount,
    Input(draft): Input<BotDraft>,
) -> Result<(StatusCode, Json<IssuedServiceAccount>), Problem> {
    let issued = auth
        .create_bot(
            user.id,
            CreateServiceAccount {
                name: draft.name,
                login: draft.login,
                token_name: draft.token_name,
            },
        )
        .await?;
    Ok((StatusCode::CREATED, Json(issued)))
}

pub(super) async fn rename_bot(
    State(auth): State<Auth>,
    CurrentAccount(user): CurrentAccount,
    Path(id): Path<Uuid>,
    Input(input): Input<NameInput>,
) -> Result<Json<ServiceAccount>, Problem> {
    Ok(Json(auth.rename_bot(user.id, id, &input.name).await?))
}

pub(super) async fn issue_bot_token(
    State(auth): State<Auth>,
    CurrentAccount(user): CurrentAccount,
    Path(id): Path<Uuid>,
    Input(draft): Input<BotTokenDraft>,
) -> Result<impl IntoResponse, Problem> {
    let mode = if draft.revoke_existing {
        BotTokenMode::Rotate
    } else {
        BotTokenMode::Add
    };
    let request = IssueBotToken {
        bot: id,
        name: &draft.name,
        mode,
    };
    Ok((
        StatusCode::CREATED,
        Json(auth.issue_bot_token(user.id, request).await?),
    ))
}

pub(super) async fn revoke_bot(
    State(auth): State<Auth>,
    CurrentAccount(user): CurrentAccount,
    Path(id): Path<Uuid>,
) -> Result<StatusCode, Problem> {
    auth.revoke_bot(user.id, id).await?;
    Ok(StatusCode::NO_CONTENT)
}
