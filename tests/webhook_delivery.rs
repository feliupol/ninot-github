//! Delivery headers GitHub sends with a webhook, checked against an HTTP receiver.

mod common;

use std::time::Duration;

use common::{Api, Receiver};
use hmac::{Hmac, Mac};
use ninot_github::Server;
use serde_json::json;
use sha2::Sha256;

const SECRET: &str = "s3cret";

/// `sha256=` plus the hex HMAC-SHA256 of `body`, keyed with `secret`.
fn signature(secret: &str, body: &[u8]) -> String {
    let mut mac = Hmac::<Sha256>::new_from_slice(secret.as_bytes()).unwrap();
    mac.update(body);
    let hex: String = mac
        .finalize()
        .into_bytes()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    format!("sha256={hex}")
}

/// Whether `value` is a UUID in canonical 8-4-4-4-12 hex form.
fn is_uuid(value: &str) -> bool {
    let parts: Vec<&str> = value.split('-').collect();
    parts.len() == 5
        && [8, 4, 4, 4, 12].iter().zip(parts).all(|(width, part)| {
            part.len() == *width && part.chars().all(|char| char.is_ascii_hexdigit())
        })
}

#[test]
fn delivery_headers_match_github() {
    let server = Server::start().unwrap();
    let admin = Api::admin(&server);
    assert_eq!(
        admin.post("/user/repos", json!({ "name": "tool" })).status,
        201
    );
    let receiver = Receiver::start(200);
    let hook = admin.post(
        "/repos/admin/tool/hooks",
        json!({
            "config": { "url": receiver.url, "content_type": "json", "secret": SECRET },
            "events": ["push"],
        }),
    );
    assert_eq!(hook.status, 201, "{}", hook.body);
    let ping = receiver.next();
    assert_eq!(ping.headers["x-github-event"], "ping");
    let guid = ping.headers["x-github-delivery"].clone();
    assert!(is_uuid(&guid), "{guid}");
    assert_eq!(
        ping.headers["x-github-hook-id"],
        hook.body["id"].to_string()
    );
    assert_eq!(ping.headers["content-type"], "application/json");
    assert!(
        ping.headers["user-agent"].starts_with("GitHub-Hookshot/"),
        "{}",
        ping.headers["user-agent"]
    );
    assert_eq!(
        ping.headers["x-hub-signature-256"],
        signature(SECRET, &ping.body)
    );

    let id = hook.body["id"].as_u64().unwrap();
    assert_eq!(
        admin
            .post(&format!("/repos/admin/tool/hooks/{id}/pings"), json!({}))
            .status,
        204
    );
    let again = receiver.next();
    assert_eq!(again.headers["x-github-event"], "ping");
    assert!(is_uuid(&again.headers["x-github-delivery"]));
    assert_ne!(again.headers["x-github-delivery"], guid);
    assert_eq!(again.headers["x-github-hook-id"], id.to_string());
    assert_eq!(again.headers["content-type"], "application/json");
    assert!(again.headers["user-agent"].starts_with("GitHub-Hookshot/"));
    assert_eq!(
        again.headers["x-hub-signature-256"],
        signature(SECRET, &again.body)
    );
    server.wait_for_deliveries(2, Duration::from_secs(5));
}

/// Redelivery through `repos/redeliver-webhook-delivery` reuses `X-GitHub-Delivery`.
///
/// The fake does not implement that operation yet, so the check is unsupported.
#[test]
fn redelivery_reuses_the_delivery_guid() {
    let supported = ninot_github::IMPLEMENTED
        .iter()
        .any(|info| info.id == "repos/redeliver-webhook-delivery");
    assert!(
        !supported,
        "unsupported no longer: repos/redeliver-webhook-delivery is present; assert a redelivery reuses X-GitHub-Delivery"
    );
}
