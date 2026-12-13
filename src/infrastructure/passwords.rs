use crate::application::auth::{AuthError, Passwords};
use argon2::{
    Argon2,
    password_hash::{Error, PasswordHasher as _, PasswordVerifier as _},
};
use async_trait::async_trait;
use std::sync::Arc;
use tokio::{sync::Semaphore, task::spawn_blocking};

pub(crate) struct ArgonPasswords {
    slots: Arc<Semaphore>,
    dummy_hash: String,
}

impl ArgonPasswords {
    pub(crate) fn new() -> Result<Self, AuthError> {
        // Unknown logins go through the same password verification as existing accounts.
        let dummy_hash = hash_password("unused login timing hash")?;
        Ok(Self {
            slots: Arc::new(Semaphore::new(4)),
            dummy_hash,
        })
    }

    async fn run<T: Send + 'static>(
        &self,
        work: impl FnOnce() -> Result<T, AuthError> + Send + 'static,
    ) -> Result<T, AuthError> {
        let permit = self
            .slots
            .clone()
            .try_acquire_owned()
            .map_err(|_unavailable| AuthError::Busy)?;
        spawn_blocking(move || {
            let _permit = permit;
            work()
        })
        .await
        .map_err(AuthError::internal("run password worker"))?
    }
}

fn hash_password(password: &str) -> Result<String, AuthError> {
    Argon2::default()
        .hash_password(password.as_bytes())
        .map(|hash| hash.to_string())
        .map_err(AuthError::internal("hash password"))
}

pub(crate) async fn hash_random_unusable() -> Result<String, AuthError> {
    let mut secret = [0_u8; 32];
    getrandom::fill(&mut secret).map_err(AuthError::internal("generate placeholder secret"))?;
    let encoded = hex::encode(secret);
    spawn_blocking(move || hash_password(&encoded))
        .await
        .map_err(AuthError::internal("run password worker"))?
}

#[async_trait]
impl Passwords for ArgonPasswords {
    async fn hash(&self, password: String) -> Result<String, AuthError> {
        self.run(move || hash_password(&password)).await
    }

    async fn verify(&self, password: String, hash: Option<String>) -> Result<bool, AuthError> {
        let encoded = hash.unwrap_or_else(|| self.dummy_hash.clone());
        self.run(move || {
            match Argon2::default().verify_password(password.as_bytes(), encoded.as_str()) {
                Ok(()) => Ok(true),
                Err(Error::PasswordInvalid) => Ok(false),
                Err(error) => Err(AuthError::internal("verify password")(error)),
            }
        })
        .await
    }
}
