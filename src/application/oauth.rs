use base64::{Engine as _, engine::general_purpose::URL_SAFE_NO_PAD};
use serde::Serialize;
use sha2::{Digest as _, Sha256};
use uuid::Uuid;

use super::auth::{AccountKind, AuthError};

pub(crate) const MANAGE: &str = "mcp.manage";

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum McpAccess {
    Tasks,
    BotManagement,
    Management,
    Admin,
}
impl McpAccess {
    pub(crate) fn from_scope(scope: &str, kind: AccountKind) -> Self {
        if scope
            .split_ascii_whitespace()
            .any(|requested| requested == MANAGE)
        {
            Self::for_management(kind)
        } else {
            Self::Tasks
        }
    }

    pub(crate) const fn for_management(kind: AccountKind) -> Self {
        match kind {
            AccountKind::Bot => Self::BotManagement,
            AccountKind::Standard => Self::Management,
            AccountKind::Admin => Self::Admin,
        }
    }

    pub(crate) const fn allows_management(self) -> bool {
        !matches!(self, Self::Tasks)
    }
}
#[derive(Clone, Copy)]
pub(crate) struct McpActor {
    pub user: Uuid,
    pub access: McpAccess,
}

pub(crate) const SCOPE: &str = "mcp";

pub(crate) fn secret(prefix: &str) -> Result<String, AuthError> {
    let mut bytes = [0; 32];
    getrandom::fill(&mut bytes).map_err(AuthError::internal("generate OAuth credential"))?;
    Ok(format!("{prefix}{}", URL_SAFE_NO_PAD.encode(bytes)))
}

pub(crate) fn digest(credential: &str) -> Vec<u8> {
    Sha256::digest(credential.as_bytes()).to_vec()
}

pub(crate) fn challenge(verifier: &str) -> Option<String> {
    ((43..=128).contains(&verifier.len())
        && verifier
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || b"-._~".contains(&byte)))
    .then(|| URL_SAFE_NO_PAD.encode(digest(verifier)))
}

pub(crate) struct Consent<'request> {
    pub approver: Uuid,
    pub user: Uuid,
    pub client_id: &'request str,
    pub client_name: &'request str,
    pub resource: &'request str,
    pub redirect_uri: &'request str,
    pub challenge: &'request str,
    pub scope: &'request str,
}

pub(crate) enum Exchange<'request> {
    Code {
        redirect: &'request str,
        challenge: String,
    },
    Refresh,
}

#[derive(Serialize)]
pub(crate) struct Tokens {
    pub access_token: String,
    pub token_type: &'static str,
    pub expires_in: i32,
    pub refresh_token: String,
    pub scope: String,
}

pub(crate) struct Redemption<'request> {
    pub client: &'request str,
    pub resource: &'request str,
    pub credential: &'request str,
    pub exchange: Exchange<'request>,
    pub scope: Option<&'request str>,
}

impl Tokens {
    pub(crate) fn issue(scope: String) -> Result<Self, AuthError> {
        Ok(Self {
            access_token: secret("oa_")?,
            token_type: "Bearer",
            expires_in: 3600,
            refresh_token: secret("rt_")?,
            scope,
        })
    }
}
