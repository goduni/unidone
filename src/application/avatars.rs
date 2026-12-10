use super::auth::{AccountSummary, AuthError};
use super::projects::{ProjectAccess, ProjectFailure};
use super::spaces::{SpaceAccess, SpaceFailure};
use async_trait::async_trait;
use png::{BitDepth, ColorType, Decoder, Encoder, Info, Limits, OutputInfo};
use std::{io::Cursor, sync::Arc};
use tokio::{sync::Semaphore, task::spawn_blocking};
use uuid::Uuid;

pub(crate) type SharedAvatars = Arc<dyn Avatars>;

#[derive(Clone, Copy)]
pub(crate) enum AvatarOwner {
    User(Uuid),
    Project(Uuid),
    Space(Uuid),
}
impl AvatarOwner {
    pub(crate) fn key(self, version: Uuid) -> String {
        match self {
            Self::User(id) => format!("avatars/{id}/{version}"),
            Self::Space(id) => format!("space-avatars/{id}/{version}"),
            Self::Project(id) => format!("project-avatars/{id}/{version}"),
        }
    }
}

pub(crate) struct NewAvatar(pub SharedAvatars, pub Thumbnail);
impl NewAvatar {
    pub(crate) async fn stage(self, owner: AvatarOwner) -> Result<String, AuthError> {
        self.0.stage(owner, self.1).await
    }
}

#[async_trait]
pub(crate) trait Avatars: Send + Sync {
    async fn stage(&self, owner: AvatarOwner, image: Thumbnail) -> Result<String, AuthError>;
    async fn replace_project(
        &self,
        access: ProjectAccess,
        image: Thumbnail,
    ) -> Result<(), ProjectFailure>;
    async fn change_space(
        &self,
        access: SpaceAccess,
        image: Option<Thumbnail>,
    ) -> Result<(), SpaceFailure>;
    async fn replace(&self, owner: Uuid, image: Thumbnail) -> Result<AccountSummary, AuthError>;
    async fn change_bot(
        &self,
        actor: Uuid,
        bot: Uuid,
        image: Option<Thumbnail>,
    ) -> Result<(), AuthError>;
    async fn read(
        &self,
        viewer: Uuid,
        owner: AvatarOwner,
        version: Uuid,
    ) -> Result<Option<Vec<u8>>, AuthError>;
}

pub(crate) struct Thumbnail(Vec<u8>);
impl Thumbnail {
    pub(crate) async fn prepare(
        work: impl FnOnce() -> Result<Self, AuthError> + Send + 'static,
    ) -> Result<Self, AuthError> {
        static SLOTS: Semaphore = Semaphore::const_new(4);
        let permit = SLOTS.try_acquire().map_err(|_busy| AuthError::Busy)?;
        spawn_blocking(move || {
            let _slot = permit;
            work()
        })
        .await
        .map_err(AuthError::internal("prepare avatar"))?
    }

    pub(crate) const LIMIT: usize = 1152 * 1024;

    pub(crate) fn decode(bytes: &[u8]) -> Result<Self, AuthError> {
        const MEMORY: Limits = Limits {
            bytes: 4 * 1024 * 1024,
        };
        let mut decoder = Decoder::new_with_limits(Cursor::new(bytes), MEMORY);
        decoder.set_ignore_iccp_chunk(true);
        decoder.set_ignore_text_chunk(true);
        let mut reader = decoder
            .read_info()
            .map_err(|_malformed| AuthError::InvalidAvatar)?;
        validate_dimensions(reader.info())?;
        let mut pixels = vec![
            0;
            reader
                .output_buffer_size()
                .ok_or(AuthError::InvalidAvatar)?
        ];
        let frame = reader
            .next_frame(&mut pixels)
            .map_err(|_malformed| AuthError::InvalidAvatar)?;
        encode_frame(&frame, &pixels)
    }
    pub(crate) fn into_bytes(self) -> Vec<u8> {
        self.0
    }
}

fn validate_dimensions(header: &Info<'_>) -> Result<(), AuthError> {
    if (1..=512).contains(&header.width)
        && header.height == header.width
        && header.bit_depth == BitDepth::Eight
        && matches!(header.color_type, ColorType::Rgb | ColorType::Rgba)
        && header.animation_control.is_none()
    {
        Ok(())
    } else {
        Err(AuthError::InvalidAvatar)
    }
}

fn encode_frame(frame: &OutputInfo, pixels: &[u8]) -> Result<Thumbnail, AuthError> {
    let mut output = Vec::new();
    {
        let mut encoder = Encoder::new(&mut output, frame.width, frame.height);
        encoder.set_color(frame.color_type);
        encoder.set_depth(frame.bit_depth);
        let mut writer = encoder
            .write_header()
            .map_err(AuthError::internal("encode avatar header"))?;
        writer
            .write_image_data(pixels)
            .map_err(AuthError::internal("encode avatar pixels"))?;
        writer
            .finish()
            .map_err(AuthError::internal("finish avatar image"))?;
    }
    Ok(Thumbnail(output))
}
