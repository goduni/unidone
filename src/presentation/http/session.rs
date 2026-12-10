use crate::application::auth::{AccountSummary, Auth, AuthError};
use crate::application::projects::ProjectAccess;
use crate::application::spaces::SpaceAccess;
use crate::domain::locale::Locale;
use crate::presentation::problem::Problem;
use axum::{
    extract::FromRequestParts,
    http::{HeaderMap, header, request::Parts},
};
use uuid::Uuid;

pub(crate) const COOKIE: &str = "__Host-unidone_session";

pub(super) struct CurrentAccount(pub AccountSummary);

impl FromRequestParts<Auth> for CurrentAccount {
    type Rejection = Problem;

    async fn from_request_parts(parts: &mut Parts, state: &Auth) -> Result<Self, Self::Rejection> {
        let token = session_cookie(&parts.headers).ok_or_else(Problem::session_required)?;
        let account = state.session(token).await.map_err(|error| {
            if matches!(error, AuthError::Unauthorized) {
                Problem::session_required()
            } else {
                Problem::from(error)
            }
        })?;
        check_account(&parts.headers, account.id)?;
        Ok(Self(account))
    }
}

impl CurrentAccount {
    pub(super) const fn project_access(&self, space: Uuid, project: Uuid) -> ProjectAccess {
        ProjectAccess {
            scope: self.access(space),
            project,
        }
    }
    pub(super) const fn access(&self, space: Uuid) -> SpaceAccess {
        SpaceAccess {
            actor: self.0.id,
            space,
        }
    }
}

pub(in crate::presentation) fn check_account(
    headers: &HeaderMap,
    account: Uuid,
) -> Result<(), Problem> {
    if let Some(expected) = headers.get("x-unidone-account")
        && expected
            .to_str()
            .ok()
            .and_then(|account_id| Uuid::parse_str(account_id).ok())
            != Some(account)
    {
        return Err(Problem::session_required());
    }
    Ok(())
}

pub(crate) fn session_cookie(headers: &HeaderMap) -> Option<&str> {
    headers
        .get_all(header::COOKIE)
        .iter()
        .filter_map(|header| header.to_str().ok())
        .flat_map(|cookies| cookies.split(';'))
        .filter_map(|pair| pair.trim().split_once('='))
        .find_map(|(name, secret)| (name == COOKIE && secret.len() == 64).then_some(secret))
}

pub(crate) fn set_cookie(token: &str) -> String {
    format!("{COOKIE}={token}; Path=/; HttpOnly; Secure; SameSite=Lax")
}

pub(in crate::presentation) fn locale_from_headers(headers: &HeaderMap) -> Locale {
    Locale::from_accept_language(
        headers
            .get(header::ACCEPT_LANGUAGE)
            .and_then(|raw| raw.to_str().ok()),
    )
}
