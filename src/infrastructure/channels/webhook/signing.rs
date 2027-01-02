use crate::application::channels::{ChannelError, ChannelMessage, build_message_link};
use aws_lc_rs::hmac;
use serde::Serialize;
use serde_json::Value;
use time::{OffsetDateTime, format_description::well_known::Rfc3339};
use uuid::Uuid;

const SECRET_BYTES: usize = 32;
pub(super) const HEADER_EVENT: &str = "X-Unidone-Event";
pub(super) const HEADER_DELIVERY: &str = "X-Unidone-Delivery";
pub(super) const HEADER_TIMESTAMP: &str = "X-Unidone-Timestamp";
pub(super) const HEADER_SIGNATURE: &str = "X-Unidone-Signature-256";

#[derive(Serialize)]
pub(super) struct WebhookPayload<'msg> {
    pub event: &'msg str,
    pub delivery_id: Uuid,
    pub timestamp: String,
    pub space_id: Option<Uuid>,
    pub project_id: Option<Uuid>,
    pub summary: &'msg str,
    pub details: &'msg Value,
    pub url: Option<String>,
}

pub(crate) fn generate_signing_secret() -> Result<String, ChannelError> {
    let mut raw = [0_u8; SECRET_BYTES];
    getrandom::fill(&mut raw).map_err(ChannelError::storage("generate webhook signing secret"))?;
    Ok(format!("whsec_{}", hex::encode(raw)))
}

pub(super) fn serialize_payload(
    message: &ChannelMessage,
    now: OffsetDateTime,
) -> Result<String, String> {
    let timestamp = now
        .format(&Rfc3339)
        .map_err(|err| format!("Failed to format webhook timestamp: {err}"))?;
    let payload = WebhookPayload {
        event: &message.event_kind,
        delivery_id: message.delivery_id,
        timestamp,
        space_id: message.space_id,
        project_id: message.project_id,
        summary: &message.summary,
        details: &message.details,
        url: build_message_link(message).map(|(link, _)| link),
    };
    serde_json::to_string(&payload)
        .map_err(|err| format!("Failed to serialize webhook payload: {err}"))
}

/// Computes `sha256=<hex(HMAC-SHA256(secret, "{timestamp}.{body}"))>`.
pub(super) fn sign_payload(secret: &str, timestamp: i64, body: &[u8]) -> String {
    let key = hmac::Key::new(hmac::HMAC_SHA256, secret.as_bytes());
    let mut context = hmac::Context::with_key(&key);
    let prefix = format!("{timestamp}.");
    context.update(prefix.as_bytes());
    context.update(body);
    let tag = context.sign();
    format!("sha256={}", hex::encode(tag.as_ref()))
}

#[cfg(test)]
pub(super) fn verify_signature(secret: &str, timestamp: i64, body: &[u8], header: &str) -> bool {
    let Some(hex_sig) = header.strip_prefix("sha256=") else {
        return false;
    };
    let Ok(provided) = hex::decode(hex_sig) else {
        return false;
    };
    let key = hmac::Key::new(hmac::HMAC_SHA256, secret.as_bytes());
    let mut signed_input = format!("{timestamp}.").into_bytes();
    signed_input.extend_from_slice(body);
    hmac::verify(&key, &signed_input, &provided).is_ok()
}

#[cfg(test)]
mod tests {
    use super::{generate_signing_secret, serialize_payload, sign_payload, verify_signature};
    use crate::{application::channels::ChannelMessage, domain::locale::Locale};
    use serde_json::{Value, json};
    use time::OffsetDateTime;
    use uuid::Uuid;

    #[test]
    fn generates_high_entropy_prefixed_secrets() {
        let first = generate_signing_secret().expect("first secret");
        let second = generate_signing_secret().expect("second secret");
        assert!(first.starts_with("whsec_"), "prefix");
        assert_eq!(first.len(), 70, "whsec_ + 64 hex chars");
        assert_ne!(first, second, "secrets must be distinct");
    }

    #[test]
    fn hmac_signature_verifies_valid_input() {
        let key = "whsec_aaaa1111";
        let ts = 1_798_849_200_i64;
        let body = br#"{"event":"task_created"}"#;
        let header = sign_payload(key, ts, body);
        assert!(header.starts_with("sha256="), "sha256 prefix");
        assert!(verify_signature(key, ts, body, &header), "valid signature");
    }

    #[test]
    fn hmac_signature_rejects_tampered_inputs() {
        let key = "whsec_aaaa1111";
        let ts = 1_798_849_200_i64;
        let body = br#"{"event":"task_created"}"#;
        let header = sign_payload(key, ts, body);
        assert!(!verify_signature(key, ts + 1, body, &header), "ts");
        assert!(
            !verify_signature(key, ts, br#"{"event":"task_deleted"}"#, &header),
            "body"
        );
        assert!(!verify_signature("whsec_wrong", ts, body, &header), "key");
        assert!(!verify_signature(key, ts, body, "md5=deadbeef"), "alg");
    }

    fn sample_comment_message(
        delivery_id: Uuid,
        space_id: Uuid,
        project_id: Uuid,
    ) -> ChannelMessage {
        ChannelMessage {
            delivery_id,
            event_kind: String::from("comment_created"),
            summary: String::from("New comment · WEB-1"),
            details: json!({
                "task_id": "11111111-1111-4111-8111-111111111111",
                "comment_id": "22222222-2222-4222-8222-222222222222",
                "task_key": "WEB-1",
            }),
            space_id: Some(space_id),
            project_id: Some(project_id),
            public_base_url: Some(String::from("https://unidone.example")),
            locale: Locale::En,
        }
    }

    #[test]
    fn serializes_structured_webhook_payload_with_deep_link() {
        let delivery_id = Uuid::new_v4();
        let space_id = Uuid::new_v4();
        let project_id = Uuid::new_v4();
        let message = sample_comment_message(delivery_id, space_id, project_id);
        let raw = serialize_payload(&message, OffsetDateTime::UNIX_EPOCH).expect("serialize");
        let parsed: Value = serde_json::from_str(&raw).expect("valid json");
        assert_eq!(parsed["event"], "comment_created");
        assert_eq!(parsed["delivery_id"], delivery_id.to_string());
        assert_eq!(parsed["timestamp"], "1970-01-01T00:00:00Z");
        assert_eq!(parsed["space_id"], space_id.to_string());
        assert_eq!(parsed["project_id"], project_id.to_string());
        assert_eq!(parsed["summary"], "New comment · WEB-1");
        assert_eq!(
            parsed["url"],
            format!(
                "https://unidone.example/spaces/{space_id}/projects/{project_id}/tasks/11111111-1111-4111-8111-111111111111?comment=22222222-2222-4222-8222-222222222222"
            )
        );
    }
}
