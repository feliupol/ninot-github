//! Schema checks for deliveries, including variants that share an Octokit example.

use std::path::Path;
use std::time::Duration;

use ninot_github::fixtures::{CheckRunSeed, PullRequestSeed, SeedField};
use ninot_github::server::Options;
use ninot_github::{Delivery, Server};
use serde_json::{Value, json};

use crate::common::{self, Api, Receiver};

/// Validate every payload against the pinned schemas, including actions without examples.
pub(super) fn server() -> Server {
    Server::start_with(Options {
        validate_responses: true,
        ..Options::default()
    })
    .unwrap()
}

/// Server records pinned schema mismatches in the delivery error. Check every payload before
/// the example comparison keeps just one per event and action.
pub(super) fn assert_valid(deliveries: &[Delivery]) {
    let failures: Vec<_> = deliveries
        .iter()
        .filter_map(|delivery| {
            let error = delivery.error.as_ref()?;
            Some(format!(
                "{} {}\n{error}",
                delivery.event,
                delivery.payload()["action"]
            ))
        })
        .collect();
    assert!(
        failures.is_empty(),
        "{} schema failures:\n{}",
        failures.len(),
        failures.join("\n---\n")
    );
    for event in ["create", "delete"] {
        for kind in ["branch", "tag"] {
            assert!(
                deliveries
                    .iter()
                    .any(|d| d.event == event && d.payload()["ref_type"] == kind),
                "missing {event} for {kind}"
            );
        }
    }
    for is_pull in [false, true] {
        assert!(
            deliveries.iter().any(|d| {
                if d.event != "issue_comment" {
                    return false;
                }
                let payload = d.payload();
                payload["action"] == "created"
                    && payload["issue"]["pull_request"].is_object() == is_pull
            }),
            "missing issue_comment created (pull request: {is_pull})"
        );
    }
}

/// Subscribe after seeding the repository so the first delivery is the ping.
fn subscribe(server: &Server, owner: &str, events: &[&str]) {
    let receiver = Receiver::start(200);
    let hook = Api::admin(server).post(
        &format!("/repos/{owner}/tool/hooks"),
        json!({ "config": { "url": receiver.url, "content_type": "json" }, "events": events }),
    );
    assert_eq!(hook.status, 201, "{}", hook.body);
}

/// Require a clean ping and one schema-valid delivery per expected event, in order.
fn payloads(server: &Server, events: &[&str]) -> Vec<Value> {
    let count = events.len();
    let deliveries = server.wait_for_deliveries(count + 1, Duration::from_secs(5));
    assert_eq!(deliveries.len(), count + 1);
    assert_eq!(deliveries[0].event, "ping");
    assert_eq!(deliveries[0].error, None);
    deliveries[1..]
        .iter()
        .zip(events)
        .map(|(d, &event)| {
            assert_eq!(d.error, None, "{event}: {}", d.payload());
            assert_eq!(d.event, event);
            d.payload()
        })
        .collect()
}

#[test]
fn a_team_review_request_matches_its_schema() {
    let server = server();
    let org = server.add_org("acme", &["admin"]);
    org.add_team("reviewers", &["admin"]).unwrap();
    let repository = server
        .add_repository("acme", "tool", false, None, None, "main")
        .unwrap();
    repository
        .add_pull_request(2, PullRequestSeed::default())
        .unwrap();
    subscribe(&server, "acme", &["pull_request"]);
    let requested = Api::admin(&server).post(
        "/repos/acme/tool/pulls/2/requested_reviewers",
        json!({"team_reviewers": ["reviewers"]}),
    );
    assert_eq!(requested.status, 201, "{}", requested.body);
    let payload = &payloads(&server, &["pull_request"])[0];
    assert_eq!(payload["action"], "review_requested");
    assert_eq!(payload["requested_team"]["slug"], "reviewers");
}

#[test]
fn checks_without_an_app_use_the_stand_in_and_pending_runs_are_queued() {
    let server = server();
    let repository = server
        .add_repository("admin", "tool", false, None, None, "main")
        .unwrap();
    let commit = repository
        .commit_file("main", Path::new("file.txt"), b"one\n", "Add file")
        .unwrap();
    subscribe(&server, "admin", &["check_run"]);
    commit.add_check_run(CheckRunSeed::default()).unwrap();
    commit
        .add_check_run(CheckRunSeed {
            status: SeedField::present("pending".to_owned()),
            ..CheckRunSeed::default()
        })
        .unwrap();
    let runs = payloads(&server, &["check_run", "check_run"]);
    assert_eq!(runs[0]["action"], "created");
    assert_eq!(runs[0]["check_run"]["app"]["name"], "ninot-github");
    assert_eq!(runs[0]["check_run"]["app"]["events"], json!([]));
    assert_eq!(runs[1]["action"], "created");
    assert_eq!(runs[1]["check_run"]["status"], "queued");
}

#[test]
fn a_rerequested_skipped_run_has_a_neutral_suite() {
    let server = server();
    let repository = server
        .add_repository("admin", "tool", false, None, None, "main")
        .unwrap();
    repository.add_installation(7).unwrap();
    let commit = repository
        .commit_file("main", Path::new("file.txt"), b"one\n", "Add file")
        .unwrap();
    let token = super::collect::app_token(&server, 7);
    let app = Api::new(&server, Some(&token));
    let created = app.post(
        "/repos/admin/tool/check-runs",
        json!({
            "name": "tests", "head_sha": commit.sha(), "conclusion": "skipped"
        }),
    );
    assert_eq!(created.status, 201, "{}", created.body);
    subscribe(&server, "admin", &["check_run"]);
    let result = app.post(
        &format!(
            "/repos/admin/tool/check-runs/{}/rerequest",
            created.body["id"]
        ),
        json!({}),
    );
    assert_eq!(result.status, 201, "{}", result.body);
    let payload = &payloads(&server, &["check_run"])[0];
    assert_eq!(payload["action"], "rerequested");
    assert_eq!(payload["check_run"]["conclusion"], "skipped");
    assert_eq!(payload["check_run"]["check_suite"]["conclusion"], "neutral");
}

#[test]
fn pushing_and_deleting_a_branch_delivers_create_and_delete() {
    let server = server();
    server
        .add_repository("admin", "tool", false, None, None, "main")
        .unwrap();
    let work = common::TempDir::new();
    common::git_ok(&work.0, &["init", "-q", "-b", "main"]);
    common::commit_file(&work.0, "file.txt", "one");
    let url = common::clone_url(&server, "admin", "tool", Some(server.admin_token()));
    common::git_ok(&work.0, &["push", "-q", &url, "main"]);
    subscribe(&server, "admin", &["create", "delete"]);
    common::git_ok(&work.0, &["push", "-q", &url, "main:other"]);
    common::git_ok(&work.0, &["push", "-q", &url, ":other"]);
    for payload in payloads(&server, &["create", "delete"]) {
        assert_eq!(payload["ref_type"], "branch");
        assert_eq!(payload["ref"], "other");
    }
}
