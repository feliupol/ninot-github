//! Issue timeline events read back through `gh api`.

use ninot_github::Server;
use serde_json::json;

use crate::common::TempDir;
use crate::{gh, gh_json, tls_server};

const REPO: &str = "admin/tool";

fn repo(server: &Server) {
    server
        .add_repository("admin", "tool", false, None, None, "main")
        .unwrap();
}

#[test]
fn issue_events_record_a_label_and_a_close() {
    let server = tls_server();
    let config = TempDir::new();
    repo(&server);
    gh(
        &server,
        &config.0,
        &[
            "label",
            "create",
            "bug",
            "--description",
            "Something is wrong",
            "--color",
            "E99695",
            "--repo",
            REPO,
        ],
    );
    std::fs::write(
        config.join("issue.json"),
        r#"{"title":"Broken button","body":"It is stuck","labels":["bug"]}"#,
    )
    .unwrap();
    let created = gh_json(
        &server,
        &config.0,
        &[
            "api",
            "--method",
            "POST",
            "repos/admin/tool/issues",
            "--input",
            "issue.json",
            "--jq",
            "{number, title, state, labels: [.labels[].name]}",
        ],
    );
    assert_eq!(
        created,
        json!({ "number": 1, "title": "Broken button", "state": "open", "labels": ["bug"] })
    );

    std::fs::write(
        config.join("close.json"),
        r#"{"state":"closed","state_reason":"completed"}"#,
    )
    .unwrap();
    let closed = gh_json(
        &server,
        &config.0,
        &[
            "api",
            "--method",
            "PATCH",
            "repos/admin/tool/issues/1",
            "--input",
            "close.json",
            "--jq",
            "{state, state_reason}",
        ],
    );
    assert_eq!(
        closed,
        json!({ "state": "closed", "state_reason": "completed" })
    );

    let events = gh_json(
        &server,
        &config.0,
        &[
            "api",
            "repos/admin/tool/issues/1/events",
            "--jq",
            "map({event, label: .label.name})",
        ],
    );
    assert_eq!(
        events,
        json!([
            { "event": "labeled", "label": "bug" },
            { "event": "closed", "label": null }
        ])
    );
    let repo_events = gh_json(
        &server,
        &config.0,
        &[
            "api",
            "repos/admin/tool/issues/events",
            "--jq",
            "map({event, issue: .issue.number})",
        ],
    );
    assert_eq!(
        repo_events,
        json!([
            { "event": "labeled", "issue": 1 },
            { "event": "closed", "issue": 1 }
        ])
    );
    let stored = gh_json(
        &server,
        &config.0,
        &[
            "api",
            "repos/admin/tool/issues/1",
            "--jq",
            "{title, state, labels: [.labels[].name]}",
        ],
    );
    assert_eq!(
        stored,
        json!({ "title": "Broken button", "state": "closed", "labels": ["bug"] })
    );
}
