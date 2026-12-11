//! Builds one payload per delivered (event, action), the same way the webhook tests do.

use std::collections::BTreeMap;
use std::path::Path;
use std::time::Duration;

use ninot_github::fixtures::SeedField;
use ninot_github::{Server, fixtures};
use serde_json::{Value, json};

use crate::common::{Api, Receiver};

pub(crate) fn collect() -> BTreeMap<(String, String), Value> {
    let server = Server::start().unwrap();
    server.add_user("alice");
    let repository = server
        .add_repository("admin", "tool", false, None, None, "main")
        .unwrap();
    let first = repository
        .commit_file("main", Path::new("file.txt"), b"one\n", "Add file")
        .unwrap();
    let first_sha = first.sha().to_owned();
    repository
        .commit_file("feature", Path::new("file.txt"), b"one\n", "Add file")
        .unwrap();
    let second = repository
        .commit_file("main", Path::new("file.txt"), b"two\n", "Update file")
        .unwrap();
    let head = second.sha().to_owned();
    repository.add_installation(7).unwrap();
    let admin = Api::admin(&server);
    let receiver = Receiver::start(200);
    let hook = admin.post(
        "/repos/admin/tool/hooks",
        json!({
            "config": { "url": receiver.url, "content_type": "json" },
            "events": [
                "check_run", "check_suite", "create", "delete", "issue_comment", "issues",
                "pull_request", "pull_request_review", "pull_request_review_comment", "push",
                "release", "status", "workflow_job", "workflow_run",
            ],
        }),
    );
    assert_eq!(hook.status, 201, "{}", hook.body);
    assert_eq!(
        admin
            .patch(
                "/repos/admin/tool/git/refs/heads/main",
                json!({ "sha": first_sha, "force": true }),
            )
            .status,
        200
    );

    assert_eq!(
        admin
            .post("/repos/admin/tool/labels", json!({ "name": "bug" }))
            .status,
        201
    );
    let milestone = admin.post("/repos/admin/tool/milestones", json!({ "title": "v1" }));
    assert_eq!(milestone.status, 201, "{}", milestone.body);
    let issue = admin.post("/repos/admin/tool/issues", json!({ "title": "Bug" }));
    assert_eq!(issue.status, 201, "{}", issue.body);
    let number = issue.body["number"].as_u64().unwrap();
    let issue_path = format!("/repos/admin/tool/issues/{number}");
    for body in [
        json!({ "title": "Fixed", "body": "notes" }),
        json!({ "labels": ["bug"] }),
        json!({ "labels": [] }),
        json!({ "assignees": ["admin"] }),
        json!({ "assignees": [] }),
        json!({ "milestone": milestone.body["number"] }),
        json!({ "milestone": Value::Null }),
        json!({ "state": "closed" }),
        json!({ "state": "open" }),
    ] {
        assert_eq!(admin.patch(&issue_path, body).status, 200);
    }
    assert_eq!(
        admin.put(&format!("{issue_path}/lock"), json!({})).status,
        204
    );
    assert_eq!(admin.delete(&format!("{issue_path}/lock")).status, 204);
    let comment = admin.post(
        &format!("{issue_path}/comments"),
        json!({ "body": "first" }),
    );
    assert_eq!(comment.status, 201, "{}", comment.body);
    let comment_id = comment.body["id"].as_i64().unwrap();
    let comment_path = format!("/repos/admin/tool/issues/comments/{comment_id}");
    assert_eq!(
        admin
            .patch(&comment_path, json!({ "body": "second" }))
            .status,
        200
    );
    assert_eq!(admin.delete(&comment_path).status, 204);

    let pull = admin.post(
        "/repos/admin/tool/pulls",
        json!({ "title": "Draft", "head": "feature", "base": "main" }),
    );
    assert_eq!(pull.status, 201, "{}", pull.body);
    let pull_number = pull.body["number"].as_u64().unwrap();
    let pull_path = format!("/repos/admin/tool/pulls/{pull_number}");
    assert_eq!(
        admin.patch(&pull_path, json!({ "title": "Ready" })).status,
        200
    );
    assert_eq!(
        admin
            .post(
                &format!("/repos/admin/tool/issues/{pull_number}/labels"),
                json!({ "labels": ["bug"] }),
            )
            .status,
        200
    );
    assert_eq!(
        admin
            .post(
                &format!("{pull_path}/requested_reviewers"),
                json!({ "reviewers": ["alice"] }),
            )
            .status,
        201
    );
    repository
        .commit_file("feature", Path::new("file.txt"), b"two\n", "Update file")
        .unwrap();
    assert_eq!(
        admin
            .post(
                &format!("{pull_path}/reviews"),
                json!({ "event": "COMMENT", "body": "Looks good" }),
            )
            .status,
        200
    );
    repository
        .add_pull_request(99, fixtures::PullRequestSeed::default())
        .unwrap()
        .add_review_comment(fixtures::ReviewCommentSeed::default())
        .unwrap();
    assert_eq!(
        admin.patch(&pull_path, json!({ "state": "closed" })).status,
        200
    );
    assert_eq!(
        admin.patch(&pull_path, json!({ "state": "open" })).status,
        200
    );
    let merged = admin.put(&format!("{pull_path}/merge"), json!({}));
    assert_eq!(merged.status, 200, "{}", merged.body);

    for (reference, status) in [("refs/heads/topic", 201), ("refs/tags/v1", 201)] {
        assert_eq!(
            admin
                .post(
                    "/repos/admin/tool/git/refs",
                    json!({ "ref": reference, "sha": head }),
                )
                .status,
            status
        );
    }
    assert_eq!(
        admin
            .delete("/repos/admin/tool/git/refs/heads/topic")
            .status,
        204
    );
    assert_eq!(
        admin.delete("/repos/admin/tool/git/refs/tags/v1").status,
        204
    );
    let commit = repository
        .commit_file("main", Path::new("status.txt"), b"s\n", "status")
        .unwrap();
    commit
        .add_status(fixtures::CommitStatusSeed::default())
        .unwrap();

    let token = app_token(&server, 7);
    let app = Api::new(&server, Some(&token));
    let suite = app.post(
        "/repos/admin/tool/check-suites",
        json!({ "head_sha": commit.sha() }),
    );
    assert_eq!(suite.status, 201, "{}", suite.body);
    let suite_id = suite.body["id"].as_i64().unwrap();
    let check = app.post(
        "/repos/admin/tool/check-runs",
        json!({ "name": "tests", "head_sha": commit.sha(), "status": "in_progress" }),
    );
    assert_eq!(check.status, 201, "{}", check.body);
    let check_id = check.body["id"].as_i64().unwrap();
    assert_eq!(
        app.patch(
            &format!("/repos/admin/tool/check-runs/{check_id}"),
            json!({ "conclusion": "success" }),
        )
        .status,
        200
    );
    assert_eq!(
        app.post(
            &format!("/repos/admin/tool/check-runs/{check_id}/rerequest"),
            json!({}),
        )
        .status,
        201
    );
    assert_eq!(
        app.post(
            &format!("/repos/admin/tool/check-suites/{suite_id}/rerequest"),
            json!({}),
        )
        .status,
        201
    );

    let flow = repository
        .add_workflow_run(
            fixtures::WorkflowRunSeed::default(),
            vec![fixtures::JobSeed::default()],
        )
        .unwrap();
    assert_eq!(
        admin
            .post(
                &format!("/repos/admin/tool/actions/runs/{}/rerun", flow.id()),
                json!({}),
            )
            .status,
        201
    );
    repository
        .add_workflow_run(
            fixtures::WorkflowRunSeed {
                status: SeedField::present(Some("in_progress".to_owned())),
                ..fixtures::WorkflowRunSeed::default()
            },
            vec![fixtures::JobSeed {
                status: SeedField::present("in_progress".to_owned()),
                ..fixtures::JobSeed::default()
            }],
        )
        .unwrap();
    repository
        .add_workflow_run(
            fixtures::WorkflowRunSeed {
                status: SeedField::present(Some("queued".to_owned())),
                ..fixtures::WorkflowRunSeed::default()
            },
            vec![fixtures::JobSeed {
                status: SeedField::present("waiting".to_owned()),
                ..fixtures::JobSeed::default()
            }],
        )
        .unwrap();

    let draft = admin.post(
        "/repos/admin/tool/releases",
        json!({ "tag_name": "v0", "name": "Draft", "draft": true }),
    );
    assert_eq!(draft.status, 201, "{}", draft.body);
    let release = format!("/repos/admin/tool/releases/{}", draft.body["id"]);
    assert_eq!(admin.patch(&release, json!({ "draft": false })).status, 200);
    assert_eq!(
        admin.patch(&release, json!({ "name": "Renamed" })).status,
        200
    );
    assert_eq!(admin.patch(&release, json!({ "draft": true })).status, 200);
    assert_eq!(admin.delete(&release).status, 204);
    assert_eq!(
        admin
            .post(
                "/repos/admin/tool/releases",
                json!({ "tag_name": "v1-rc", "name": "RC", "prerelease": true }),
            )
            .status,
        201
    );
    finished(&server)
}

fn app_token(server: &Server, installation: u64) -> String {
    let response = reqwest::blocking::Client::new()
        .post(format!(
            "{}/app/installations/{installation}/access_tokens",
            server.url()
        ))
        .bearer_auth("eyJhbGciOiJSUzI1NiJ9.eyJpc3MiOiIxIn0.signature")
        .json(&json!({}))
        .send()
        .unwrap();
    assert_eq!(response.status(), 201, "{response:?}");
    response.json::<Value>().unwrap()["token"]
        .as_str()
        .unwrap()
        .to_owned()
}

fn finished(server: &Server) -> BTreeMap<(String, String), Value> {
    let deadline = std::time::Instant::now() + Duration::from_secs(8);
    loop {
        let deliveries = server.deliveries();
        if !deliveries.is_empty() && deliveries.iter().all(ninot_github::Delivery::finished) {
            let mut payloads = BTreeMap::new();
            for delivery in deliveries {
                assert!(
                    delivery.error.is_none(),
                    "{} {}: {}",
                    delivery.event,
                    delivery.payload()["action"],
                    delivery.error.as_deref().unwrap_or("")
                );
                let action = delivery
                    .payload()
                    .get("action")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_owned();
                payloads
                    .entry((delivery.event.clone(), action))
                    .or_insert_with(|| delivery.payload());
            }
            return payloads;
        }
        assert!(
            std::time::Instant::now() < deadline,
            "deliveries did not finish"
        );
        std::thread::sleep(Duration::from_millis(30));
    }
}
