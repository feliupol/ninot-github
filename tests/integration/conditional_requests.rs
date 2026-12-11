//! Entity tags and conditional requests: a `304` answers a matching `If-None-Match` and is
//! not counted against the primary rate limit.

use crate::common;

use std::path::Path;

use common::{Api, Reply};
use ninot_github::Server;
use ninot_github::fixtures::{CheckRunSeed, CommitStatusSeed, SeedField};
use serde_json::json;

const PULL: &str = "/repos/admin/project/pulls/1";

/// A repository with `feature` one commit ahead of `main` and a pull request for it.
fn setup() -> (Server, String) {
    let server = Server::start().unwrap();
    server.add_user("bob");
    let repository = server
        .add_repository("admin", "project", false, None, None, "main")
        .unwrap();
    repository
        .commit_file("main", Path::new("README.md"), b"x\n", "Initial")
        .unwrap();
    let head = repository
        .commit_file("feature", Path::new("change.txt"), b"x\n", "Change")
        .unwrap()
        .sha()
        .to_owned();
    let created = Api::admin(&server).post(
        "/repos/admin/project/pulls",
        json!({"title": "Change", "head": "feature", "base": "main"}),
    );
    assert_eq!(created.status, 201, "{:?}", created.body);
    (server, head)
}

fn counter(reply: &Reply, name: &str) -> u64 {
    reply
        .header(name)
        .unwrap_or_else(|| panic!("no {name}"))
        .parse()
        .unwrap()
}

fn etag(reply: &Reply) -> String {
    reply
        .header("etag")
        .unwrap_or_else(|| panic!("no ETag on {:?}", reply.body))
        .to_owned()
}

/// Reads `path`, repeats the read with its entity tag, mutates through `mutate`, and reads again.
fn check(server: &Server, path: &str, mutate: impl FnOnce()) {
    let api = Api::admin(server);
    let first = api.get(path);
    assert_eq!(first.status, 200, "{path}: {:?}", first.body);
    let tag = etag(&first);
    let before = api.get(path);
    assert_eq!(
        before.header("etag"),
        Some(tag.as_str()),
        "{path}: the entity tag follows the content"
    );

    let unchanged = api.get_if_none_match(path, &tag);
    assert_eq!(unchanged.status, 304, "{path}");
    assert!(unchanged.body.is_null(), "{path}: {:?}", unchanged.body);
    assert_eq!(unchanged.header("etag"), Some(tag.as_str()), "{path}");
    assert_eq!(
        counter(&unchanged, "x-ratelimit-remaining"),
        counter(&before, "x-ratelimit-remaining"),
        "{path}: a 304 is free"
    );
    let counted = api.get(path);
    assert_eq!(
        counter(&counted, "x-ratelimit-remaining"),
        counter(&before, "x-ratelimit-remaining") - 1,
        "{path}"
    );

    assert_eq!(
        api.get_if_none_match(path, "\"stale\"").status,
        200,
        "{path}: another validator gets the representation"
    );

    mutate();
    let changed = api.get_if_none_match(path, &tag);
    assert_eq!(changed.status, 200, "{path}: {:?}", changed.body);
    assert_ne!(etag(&changed), tag, "{path}");
}

#[test]
fn pull_request_tag_changes_when_the_pull_request_is_updated() {
    let (server, _) = setup();
    check(&server, PULL, || {
        let updated = Api::admin(&server).patch(PULL, json!({"title": "Renamed"}));
        assert_eq!(updated.status, 200, "{:?}", updated.body);
    });
}

#[test]
fn pull_reviews_tag_changes_when_a_review_is_submitted() {
    let (server, head) = setup();
    check(&server, &format!("{PULL}/reviews"), || {
        let review = Api::admin(&server).post(
            &format!("{PULL}/reviews"),
            json!({"event": "COMMENT", "body": "Looks fine", "commit_id": head}),
        );
        assert_eq!(review.status, 200, "{:?}", review.body);
    });
}

#[test]
fn requested_reviewers_tag_changes_when_a_reviewer_is_requested() {
    let (server, _) = setup();
    check(&server, &format!("{PULL}/requested_reviewers"), || {
        let requested = Api::admin(&server).post(
            &format!("{PULL}/requested_reviewers"),
            json!({"reviewers": ["bob"]}),
        );
        assert_eq!(requested.status, 201, "{:?}", requested.body);
    });
}

#[test]
fn combined_status_tag_changes_when_a_status_is_reported() {
    let (server, head) = setup();
    let commit = server
        .repository("admin", "project")
        .unwrap()
        .commit(&head)
        .unwrap();
    check(
        &server,
        &format!("/repos/admin/project/commits/{head}/status"),
        || {
            commit
                .add_status(CommitStatusSeed {
                    state: SeedField::present("success".to_owned()),
                    context: SeedField::present("ci".to_owned()),
                    ..Default::default()
                })
                .unwrap();
        },
    );
}

#[test]
fn check_runs_tag_changes_when_a_check_run_is_created() {
    let (server, head) = setup();
    let commit = server
        .repository("admin", "project")
        .unwrap()
        .commit(&head)
        .unwrap();
    check(
        &server,
        &format!("/repos/admin/project/commits/{head}/check-runs"),
        || {
            commit
                .add_check_run(CheckRunSeed {
                    name: SeedField::present("tests".to_owned()),
                    ..Default::default()
                })
                .unwrap();
        },
    );
}

#[test]
fn repository_tag_changes_when_the_repository_is_edited() {
    let (server, _) = setup();
    check(&server, "/repos/admin/project", || {
        let edited =
            Api::admin(&server).patch("/repos/admin/project", json!({"description": "Edited"}));
        assert_eq!(edited.status, 200, "{:?}", edited.body);
    });
}

#[test]
fn user_tags_change_when_the_user_is_edited() {
    let (server, _) = setup();
    let token = server.user("admin").unwrap().add_token(&["user"]);
    for path in ["/user", "/users/admin"] {
        check(&server, path, || {
            let bio = format!("Edited {path}");
            let edited = Api::new(&server, Some(&token)).patch("/user", json!({"bio": bio}));
            assert_eq!(edited.status, 200, "{:?}", edited.body);
        });
    }
}

#[test]
fn branch_rules_answer_a_matching_tag_with_304() {
    let (server, _) = setup();
    let api = Api::admin(&server);
    let path = "/repos/admin/project/rules/branches/main";
    let first = api.get(path);
    assert_eq!(first.status, 200, "{:?}", first.body);
    let tag = etag(&first);
    let before = api.get(path);
    let unchanged = api.get_if_none_match(path, &tag);
    assert_eq!(unchanged.status, 304);
    assert_eq!(
        counter(&unchanged, "x-ratelimit-remaining"),
        counter(&before, "x-ratelimit-remaining")
    );
}

#[test]
fn authenticated_reads_are_cacheable_for_a_minute() {
    let (server, _) = setup();
    let reply = Api::admin(&server).get(PULL);
    assert_eq!(
        reply.header("cache-control"),
        Some("private, max-age=60, s-maxage=60")
    );
}

#[test]
fn search_sends_no_tag_and_every_request_is_counted() {
    let (server, _) = setup();
    let api = Api::admin(&server);
    let path = "/search/issues?q=repo:admin/project";
    let first = api.get(path);
    assert_eq!(first.status, 200, "{:?}", first.body);
    assert!(first.header("etag").is_none());
    assert_eq!(first.header("x-ratelimit-resource"), Some("search"));
    let second = api.get_if_none_match(path, "\"anything\"");
    assert_eq!(second.status, 200);
    assert_eq!(
        counter(&second, "x-ratelimit-remaining"),
        counter(&first, "x-ratelimit-remaining") - 1
    );
}

#[test]
fn not_modified_leaves_the_core_budget_alone() {
    let (server, _) = setup();
    let api = Api::admin(&server);
    let first = api.get(PULL);
    let tag = etag(&first);
    let used = counter(&first, "x-ratelimit-used");
    for _ in 0..3 {
        let reply = api.get_if_none_match(PULL, &tag);
        assert_eq!(reply.status, 304);
        assert_eq!(reply.header("x-ratelimit-resource"), Some("core"));
        assert_eq!(counter(&reply, "x-ratelimit-used"), used);
    }
    assert_eq!(counter(&api.get(PULL), "x-ratelimit-used"), used + 1);
}
