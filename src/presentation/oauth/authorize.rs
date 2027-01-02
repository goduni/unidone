use super::{
    OAuth, clients,
    error::Error,
    registration::accepts,
    view::{self, BotAccess, ConsentPage},
};
use crate::presentation::{
    http::{
        extract::Path,
        rate_limit::{AuthRateLimiter, ClientIp},
    },
    problem::Problem,
};
use crate::{
    application::{
        auth::{AccountSummary, Auth, AuthError, SessionRefresh},
        oauth::{Consent, MANAGE, SCOPE},
    },
    domain::locale::Locale,
    infrastructure::postgres::oauth::{Connection, RegisteredClient},
    presentation::http::session::{
        check_account, locale_from_headers, session_cookie, set_cookie, user_agent_from_headers,
    },
};
use axum::extract::rejection::{FormRejection, QueryRejection};
use axum::{
    Form, Json,
    extract::{Query, State},
    http::{HeaderMap, StatusCode, Uri, header, request::Parts, uri::PathAndQuery},
    response::{IntoResponse as _, Redirect, Response},
};
use base64::{Engine as _, engine::general_purpose::URL_SAFE_NO_PAD};
use serde::Deserialize;
use url::Url;
use uuid::Uuid;

#[derive(Deserialize)]
pub(super) struct Request {
    client_id: String,
    redirect_uri: String,
    response_type: Option<String>,
    scope: Option<String>,
    state: Option<String>,
    resource: Option<String>,
    code_challenge: Option<String>,
    code_challenge_method: Option<String>,
}

impl Request {
    fn redirect(&self, issuer: &str, key: &str, parameter: &str) -> Result<Response, Error> {
        let mut destination = Url::parse(&self.redirect_uri).map_err(|_invalid| {
            Error::Request(
                StatusCode::BAD_REQUEST,
                "Supply a valid registered redirect_uri.",
            )
        })?;
        {
            let mut query = destination.query_pairs_mut();
            let _ = query.append_pair(key, parameter).append_pair("iss", issuer);
            if key == "error" {
                let _ =
                    query.append_pair("error_description", super::error::description(parameter));
            }
            if let Some(state) = &self.state {
                let _ = query.append_pair("state", state);
            }
        }
        Ok(Redirect::to(destination.as_str()).into_response())
    }
    fn scope(&self) -> Result<&'static str, &'static str> {
        let scope = self.scope.as_deref().unwrap_or(SCOPE);
        let requested: Vec<_> = scope.split_ascii_whitespace().collect();
        if !requested.contains(&SCOPE)
            || requested
                .iter()
                .any(|word| !matches!(*word, SCOPE | MANAGE | "offline_access"))
        {
            return Err("invalid_scope");
        }
        let manage = requested.contains(&MANAGE);
        let offline = requested.contains(&"offline_access");
        Ok(match (manage, offline) {
            (true, true) => "mcp mcp.manage offline_access",
            (true, false) => "mcp mcp.manage",
            (false, true) => "mcp offline_access",
            (false, false) => SCOPE,
        })
    }

    fn validate(&self, resource: &str) -> Result<Parameters<'_>, &'static str> {
        if self.response_type.as_deref() != Some("code") {
            return Err("unsupported_response_type");
        }
        if self.resource.as_deref() != Some(resource) {
            return Err("invalid_target");
        }
        let challenge = self.code_challenge.as_deref().ok_or("invalid_request")?;
        if self.code_challenge_method.as_deref() != Some("S256")
            || URL_SAFE_NO_PAD
                .decode(challenge)
                .map_or(true, |bytes| bytes.len() != 32)
        {
            return Err("invalid_request");
        }
        Ok(Parameters {
            challenge,
            scope: self.scope()?,
        })
    }
}

struct CurrentSession {
    account: AccountSummary,
    refreshed_cookie: Option<String>,
}

async fn current(oauth: &OAuth, headers: &HeaderMap) -> Result<Option<CurrentSession>, AuthError> {
    let Some(secret) = session_cookie(headers) else {
        return Ok(None);
    };
    match oauth.auth.session(secret).await {
        Ok(authenticated) => {
            let refreshed_cookie = (authenticated.refresh == SessionRefresh::Extended)
                .then(|| set_cookie(secret, oauth.auth.session_ttl()));
            Ok(Some(CurrentSession {
                account: authenticated.account,
                refreshed_cookie,
            }))
        }
        Err(AuthError::Unauthorized) => Ok(None),
        Err(err) => Err(err),
    }
}

pub(super) async fn connections(
    State(oauth): State<OAuth>,
    headers: HeaderMap,
) -> Result<Response, Problem> {
    let session = current(&oauth, &headers)
        .await?
        .ok_or_else(Problem::session_required)?;
    check_account(&headers, session.account.id)?;
    let list: Vec<Connection> = oauth.store.connections(session.account.id).await?;
    attach_cookie(Json(list).into_response(), session.refreshed_cookie).map_err(Problem::from)
}

pub(super) async fn disconnect(
    State(oauth): State<OAuth>,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
) -> Result<Response, Problem> {
    let session = current(&oauth, &headers)
        .await?
        .ok_or_else(Problem::session_required)?;
    check_account(&headers, session.account.id)?;
    oauth.store.disconnect(session.account.id, id).await?;
    attach_cookie(
        StatusCode::NO_CONTENT.into_response(),
        session.refreshed_cookie,
    )
    .map_err(Problem::from)
}

async fn active_bots(oauth: &OAuth, account: Option<&AccountSummary>) -> Result<BotAccess, Error> {
    let Some(user) = account else {
        return Ok(BotAccess::Denied);
    };
    match oauth.auth.list_bots(user.id).await {
        Ok(bots) => Ok(BotAccess::Allowed(
            bots.into_iter().filter(|bot| bot.is_active).collect(),
        )),
        Err(AuthError::BotForbidden) => Ok(BotAccess::Denied),
        Err(err) => Err(err.into()),
    }
}

#[derive(Deserialize)]
pub(super) struct Decision {
    action: String,
    account_id: Option<Uuid>,
    grant_account_id: Option<Uuid>,
    login: Option<String>,
    password: Option<String>,
}

struct AuthTarget<'request> {
    uri: &'request Uri,
    req: &'request Request,
}

pub(super) async fn page(
    State(oauth): State<OAuth>,
    uri: Uri,
    query: AuthorizationQuery,
    headers: HeaderMap,
) -> Result<Response, Error> {
    let Query(request) = query?;
    let target = AuthTarget {
        uri: &uri,
        req: &request,
    };
    authorize(&oauth, &target, &headers, None).await
}

pub(super) async fn decide(
    State(oauth): State<OAuth>,
    parts: Parts,
    query: AuthorizationQuery,
    body: ConsentForm,
) -> Result<Response, Error> {
    verify_origin(&parts.headers, &oauth.issuer)?;
    let Query(request) = query?;
    let Form(form) = body?;
    if let Some(limited) = throttle_oauth_login(&parts, &form) {
        return Ok(limited);
    }
    let target = AuthTarget {
        uri: &parts.uri,
        req: &request,
    };
    authorize(&oauth, &target, &parts.headers, Some(form)).await
}

fn verify_origin(headers: &HeaderMap, issuer: &str) -> Result<(), Error> {
    if headers
        .get(header::ORIGIN)
        .and_then(|origin| origin.to_str().ok())
        != Some(issuer)
    {
        return Err(Error::Request(
            StatusCode::BAD_REQUEST,
            "Submit the consent form from this authorization server.",
        ));
    }
    Ok(())
}

fn throttle_oauth_login(parts: &Parts, form: &Decision) -> Option<Response> {
    let login = form.login.as_deref()?;
    let limiter = parts.extensions.get::<AuthRateLimiter>()?;
    let client = parts
        .extensions
        .get::<ClientIp>()
        .and_then(|ext| ext.0.as_deref());
    limiter.check_login(client, login)
}

async fn authorize(
    oauth: &OAuth,
    target: &AuthTarget<'_>,
    headers: &HeaderMap,
    decision: Option<Decision>,
) -> Result<Response, Error> {
    let client = verified_client(oauth, target.req).await?;
    let permissions = match target.req.validate(&oauth.resource) {
        Ok(valid) => valid,
        Err(error) => return target.req.redirect(&oauth.issuer, "error", error),
    };
    let (account, refreshed) = current_parts(oauth, headers).await?;
    let flow = Flow {
        uri: target.uri,
        req: target.req,
        permissions,
        name: &client.name,
        locale: resolve_locale(account.as_ref(), headers),
        user_agent: user_agent_from_headers(headers),
    };
    let response = flow.respond(oauth, account, decision).await?;
    attach_refresh_if_absent(response, refreshed)
}

async fn current_parts(
    oauth: &OAuth,
    headers: &HeaderMap,
) -> Result<(Option<AccountSummary>, Option<String>), AuthError> {
    Ok(match current(oauth, headers).await? {
        Some(session) => (Some(session.account), session.refreshed_cookie),
        None => (None, None),
    })
}

fn attach_refresh_if_absent(
    response: Response,
    refreshed: Option<String>,
) -> Result<Response, Error> {
    if response.headers().contains_key(header::SET_COOKIE) {
        Ok(response)
    } else {
        with_cookie(response, refreshed)
    }
}

fn resolve_locale(account: Option<&AccountSummary>, headers: &HeaderMap) -> Locale {
    account.map_or_else(|| locale_from_headers(headers), |user| user.locale)
}

async fn verified_client(oauth: &OAuth, req: &Request) -> Result<RegisteredClient, Error> {
    let client = clients::lookup(oauth, &req.client_id).await?;
    if !accepts(&client.redirect_uris, &req.redirect_uri) {
        return Err(Error::Request(
            StatusCode::BAD_REQUEST,
            "Use a redirect_uri registered for this client.",
        ));
    }
    Ok(client)
}

struct Parameters<'request> {
    challenge: &'request str,
    scope: &'static str,
}
struct Flow<'request> {
    uri: &'request Uri,
    req: &'request Request,
    permissions: Parameters<'request>,
    name: &'request str,
    locale: Locale,
    user_agent: Option<&'request str>,
}
struct Identity {
    account: AccountSummary,
    cookie: Option<String>,
}

impl Decision {
    async fn identity(
        &self,
        auth: &Auth,
        current: Option<AccountSummary>,
        user_agent: Option<&str>,
    ) -> Result<Identity, AuthError> {
        if let Some(account) = current {
            if self.account_id != Some(account.id) {
                return Err(AuthError::Unauthorized);
            }
            return Ok(Identity {
                account,
                cookie: None,
            });
        }
        let login = self.login.as_deref().ok_or(AuthError::Unauthorized)?;
        let password = self.password.clone().unwrap_or_default();
        let (account, token) = auth.login(login, password, user_agent).await?;
        Ok(Identity {
            account,
            cookie: Some(set_cookie(&token, auth.session_ttl())),
        })
    }
}

impl Flow<'_> {
    async fn respond(
        &self,
        oauth: &OAuth,
        account: Option<AccountSummary>,
        decision: Option<Decision>,
    ) -> Result<Response, Error> {
        match decision {
            None => self.show_page(oauth, account.as_ref(), "").await,
            Some(form) if form.action == "deny" => {
                self.req.redirect(&oauth.issuer, "error", "access_denied")
            }
            Some(form) if form.action == "signin" => self.signin(oauth, account, form).await,
            Some(form) if form.action == "allow" => self.approve(oauth, account, form).await,
            Some(_form) => Err(Error::Request(
                StatusCode::BAD_REQUEST,
                "Submit the consent form with action=allow, action=signin, or action=deny.",
            )),
        }
    }

    async fn show_page(
        &self,
        oauth: &OAuth,
        account: Option<&AccountSummary>,
        error: &str,
    ) -> Result<Response, Error> {
        let bots = active_bots(oauth, account).await?;
        let page = self.consent_page(account, &bots, error);
        Ok(view::render(&page).into_response())
    }

    async fn signin(
        &self,
        oauth: &OAuth,
        current: Option<AccountSummary>,
        form: Decision,
    ) -> Result<Response, Error> {
        let identity = match form.identity(&oauth.auth, current, self.user_agent).await {
            Ok(identity) => identity,
            Err(AuthError::Unauthorized) => return Ok(self.login_error()),
            Err(error) => return Err(error.into()),
        };
        let target = self
            .uri
            .path_and_query()
            .map_or("/oauth/authorize", PathAndQuery::as_str);
        with_cookie(Redirect::to(target).into_response(), identity.cookie)
    }

    async fn approve(
        &self,
        oauth: &OAuth,
        current: Option<AccountSummary>,
        form: Decision,
    ) -> Result<Response, Error> {
        let identity = match form.identity(&oauth.auth, current, self.user_agent).await {
            Ok(identity) => identity,
            Err(AuthError::Unauthorized) => return Ok(self.login_error()),
            Err(error) => return Err(error.into()),
        };
        let target = form.grant_account_id.unwrap_or(identity.account.id);
        let consent = self.consent(identity.account.id, target, &oauth.resource);
        let response = match oauth.store.authorize(consent).await {
            Ok(code) => self.req.redirect(&oauth.issuer, "code", &code)?,
            Err(AuthError::Unauthorized) => self.target_error(oauth, &identity.account).await?,
            Err(error) => return Err(error.into()),
        };
        with_cookie(response, identity.cookie)
    }

    async fn target_error(
        &self,
        oauth: &OAuth,
        account: &AccountSummary,
    ) -> Result<Response, Error> {
        let message = match account.locale {
            Locale::Ru => {
                "<p role=alert>Выбранный аккаунт недоступен для подключения. Выберите другой аккаунт и повторите попытку.</p>"
            }
            Locale::En => {
                "<p role=alert>The selected account cannot be connected. Choose another account and try again.</p>"
            }
        };
        let body = self.show_page(oauth, Some(account), message).await?;
        Ok((StatusCode::FORBIDDEN, body).into_response())
    }

    fn login_error(&self) -> Response {
        let message = match self.locale {
            Locale::Ru => {
                "<p role=alert>Проверьте логин и пароль. Если аккаунт изменился, откройте подключение заново.</p>"
            }
            Locale::En => {
                "<p role=alert>Check your login and password. If the account changed, restart the connection flow.</p>"
            }
        };
        let page = self.consent_page(None, &BotAccess::Denied, message);
        (StatusCode::UNAUTHORIZED, view::render(&page)).into_response()
    }

    fn consent_page<'page>(
        &'page self,
        account: Option<&'page AccountSummary>,
        bots: &'page BotAccess,
        error: &'page str,
    ) -> ConsentPage<'page> {
        ConsentPage {
            client_name: self.name,
            client_id: &self.req.client_id,
            callback: &self.req.redirect_uri,
            scope: self.permissions.scope,
            account,
            bots,
            error,
            locale: account.map_or(self.locale, |user| user.locale),
        }
    }

    fn consent<'grant>(
        &'grant self,
        approver: Uuid,
        user: Uuid,
        resource: &'grant str,
    ) -> Consent<'grant> {
        Consent {
            approver,
            user,
            client_id: &self.req.client_id,
            client_name: self.name,
            resource,
            redirect_uri: &self.req.redirect_uri,
            challenge: self.permissions.challenge,
            scope: self.permissions.scope,
        }
    }
}

fn with_cookie(response: Response, session: Option<String>) -> Result<Response, Error> {
    attach_cookie(response, session).map_err(Error::from)
}

fn attach_cookie(mut response: Response, session: Option<String>) -> Result<Response, AuthError> {
    if let Some(cookie) = session {
        let _ = response.headers_mut().insert(
            header::SET_COOKIE,
            cookie
                .parse()
                .map_err(AuthError::internal("encode session cookie"))?,
        );
    }
    Ok(response)
}

type AuthorizationQuery = Result<Query<Request>, QueryRejection>;

type ConsentForm = Result<Form<Decision>, FormRejection>;
