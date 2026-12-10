use aws_config::BehaviorVersion;
use aws_sdk_s3::{
    Client,
    config::Builder,
    operation::{get_object::GetObjectError, head_object::HeadObjectError},
    presigning::{PresignedRequest, PresigningConfig},
};
use percent_encoding::{NON_ALPHANUMERIC, utf8_percent_encode};
use std::{collections::BTreeMap, env, io, time::Duration};
use time::OffsetDateTime;

#[derive(Clone)]
pub(crate) struct Files {
    client: Client,
    bucket: String,
}

impl Files {
    pub(crate) async fn put_avatar(&self, key: &str, bytes: Vec<u8>) -> io::Result<()> {
        let _ = self
            .client
            .put_object()
            .bucket(&self.bucket)
            .key(key)
            .content_type("image/png")
            .body(bytes.into())
            .send()
            .await
            .map_err(io::Error::other)?;
        Ok(())
    }
    pub(crate) async fn get_avatar(&self, key: &str) -> io::Result<Option<Vec<u8>>> {
        let request = self.client.get_object().bucket(&self.bucket).key(key);
        match request.send().await {
            Ok(download) => {
                let image = download.body.collect().await.map_err(io::Error::other)?;
                Ok(Some(image.into_bytes().to_vec()))
            }
            Err(error)
                if error
                    .as_service_error()
                    .is_some_and(GetObjectError::is_no_such_key) =>
            {
                Ok(None)
            }
            Err(error) => Err(io::Error::other(error)),
        }
    }
    pub(crate) async fn sign_put(&self, key: &str, size: i64) -> io::Result<SignedPut> {
        let expiry =
            PresigningConfig::expires_in(Duration::from_hours(1)).map_err(io::Error::other)?;
        let expires_at = expiry
            .start_time()
            .checked_add(expiry.expires())
            .ok_or_else(|| io::Error::other("invalid upload expiry"))?;
        let request = self
            .client
            .put_object()
            .bucket(&self.bucket)
            .key(key)
            .content_length(size)
            .if_none_match("*")
            .presigned(expiry)
            .await
            .map_err(io::Error::other)?;
        Ok(SignedPut::new(&request, expires_at.into()))
    }

    pub(crate) async fn object_size(&self, key: &str) -> io::Result<Option<i64>> {
        let request = self.client.head_object().bucket(&self.bucket).key(key);
        match request.send().await {
            Ok(head) => head
                .content_length()
                .map(Some)
                .ok_or_else(|| io::Error::other("missing S3 Content-Length")),
            Err(failure)
                if failure
                    .as_service_error()
                    .is_some_and(HeadObjectError::is_not_found) =>
            {
                Ok(None)
            }
            Err(failure) => Err(io::Error::other(failure)),
        }
    }
    pub(crate) async fn configured() -> io::Result<Self> {
        let bucket = env::var("AWS_BUCKET")
            .ok()
            .filter(|bucket| !bucket.trim().is_empty())
            .ok_or_else(|| {
                io::Error::new(
                    io::ErrorKind::InvalidInput,
                    "AWS_BUCKET is required for attachments",
                )
            })?;
        let config = aws_config::load_defaults(BehaviorVersion::latest()).await;
        let s3 = Builder::from(&config)
            .force_path_style(has_custom_s3_endpoint())
            .build();
        Ok(Self {
            client: Client::from_conf(s3),
            bucket,
        })
    }

    pub(crate) async fn sign_get(&self, key: &str, name: &str) -> io::Result<String> {
        let expiry =
            PresigningConfig::expires_in(Duration::from_mins(5)).map_err(io::Error::other)?;
        let encoded = utf8_percent_encode(name, NON_ALPHANUMERIC);
        let request = self
            .client
            .get_object()
            .bucket(&self.bucket)
            .key(key)
            .response_content_disposition(format!("attachment; filename*=UTF-8''{encoded}"))
            .response_content_type("application/octet-stream")
            .response_cache_control("private, no-store")
            .presigned(expiry)
            .await
            .map_err(io::Error::other)?;
        Ok(request.uri().to_owned())
    }

    pub(crate) async fn delete(&self, key: &str) -> io::Result<()> {
        let _ = self
            .client
            .delete_object()
            .bucket(&self.bucket)
            .key(key)
            .send()
            .await
            .map_err(io::Error::other)?;
        Ok(())
    }
}
pub(crate) struct SignedPut {
    pub url: String,
    pub headers: BTreeMap<String, String>,
    pub expires_at: OffsetDateTime,
}

impl SignedPut {
    fn new(request: &PresignedRequest, expires_at: OffsetDateTime) -> Self {
        Self {
            url: request.uri().to_owned(),
            headers: request
                .headers()
                .map(|(name, setting)| (name.to_owned(), setting.to_owned()))
                .collect(),
            expires_at,
        }
    }
}

fn has_custom_s3_endpoint() -> bool {
    env::var("AWS_ENDPOINT_URL_S3").is_ok_and(|raw| !raw.trim().is_empty())
}
