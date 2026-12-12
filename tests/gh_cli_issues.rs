//! Labels, and issue timeline events read back through `gh api`.
//!
//! `gh issue` talks to GraphQL mutations and connections this fake does not implement. Those
//! commands stay out of this file; a test here asserts command output and REST state.
#![cfg(unix)]

mod common;

use common::TempDir;
use common::gh::{gh, gh_json, gh_output, tls_server};
use serde_json::{Value, json};

const REPO: &str = "admin/tool";

fn repo(server: &common::gh::Fake) {
    server
        .add_repository("admin", "tool", false, None, None, "main")
        .unwrap();
}

fn labels(server: &common::gh::Fake, config: &std::path::Path) -> Value {
    gh_json(
        server,
        config,
        &[
            "api",
            "repos/admin/tool/labels",
            "--jq",
            "map({name, color, description})",
        ],
    )
}

#[test]
fn label_create_edit_and_delete() {
    let server = tls_server();
    let config = TempDir::new();
    repo(&server);

    assert_eq!(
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
        ),
        ""
    );
    assert_eq!(
        labels(&server, &config.0),
        json!([{ "name": "bug", "color": "e99695", "description": "Something is wrong" }])
    );

    gh(
        &server,
        &config.0,
        &[
            "label",
            "create",
            "bug",
            "--description",
            "Updated in place",
            "--color",
            "B60205",
            "--force",
            "--repo",
            REPO,
        ],
    );
    assert_eq!(
        labels(&server, &config.0),
        json!([{ "name": "bug", "color": "b60205", "description": "Updated in place" }])
    );

    gh(
        &server,
        &config.0,
        &[
            "label",
            "edit",
            "bug",
            "--name",
            "defect",
            "--description",
            "Bigger than a bug",
            "--color",
            "FF0000",
            "--repo",
            REPO,
        ],
    );
    assert_eq!(
        labels(&server, &config.0),
        json!([{
            "name": "defect",
            "color": "ff0000",
            "description": "Bigger than a bug",
        }])
    );

    gh(
        &server,
        &config.0,
        &["label", "delete", "defect", "--yes", "--repo", REPO],
    );
    assert_eq!(labels(&server, &config.0), json!([]));
    let missing = gh_output(
        &server,
        &config.0,
        &["api", "repos/admin/tool/labels/defect"],
    );
    assert!(!missing.status.success());
    let text = String::from_utf8_lossy(&missing.stdout).into_owned()
        + &String::from_utf8_lossy(&missing.stderr);
    assert!(text.contains("Not Found"), "{text}");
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
