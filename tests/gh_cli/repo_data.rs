//! Repository metadata, Actions secrets, search, git data, check runs, and release webhooks.

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use ninot_github::fixtures::ActionsPublicKeySeed;
use serde_json::{Value, json};

use crate::common::TempDir;
use crate::{gh, gh_as, gh_json, tls_server};

/// Base64 X25519 public key `gh secret set` encrypts against. The private key is unused:
/// the test checks that the secret was stored, not that it decrypts.
const PUBLIC_KEY: &str = "D0Zh13F1ZkKV7yPXHYVsv2Mk+qGo7LuxSTk9ev5iRB0=";

#[test]
fn repo_view_reports_metadata() {
    let server = tls_server();
    let config = TempDir::new();
    let repository = server
        .add_repository(
            "admin",
            "tool",
            false,
            Some("A handy tool".to_owned()),
            None,
            "main",
        )
        .unwrap();
    repository
        .commit_file(
            "main",
            std::path::Path::new("README.md"),
            b"hello\n",
            "Initial",
        )
        .unwrap();

    let viewed = gh_json(
        &server,
        &config.0,
        &[
            "repo",
            "view",
            "admin/tool",
            "--json",
            "nameWithOwner,description,isFork,isPrivate,visibility,hasIssuesEnabled,viewerPermission,defaultBranchRef",
        ],
    );
    assert_eq!(
        viewed,
        json!({
            "nameWithOwner": "admin/tool",
            "description": "A handy tool",
            "isFork": false,
            "isPrivate": false,
            "visibility": "PUBLIC",
            "hasIssuesEnabled": true,
            "viewerPermission": "ADMIN",
            "defaultBranchRef": { "name": "main" },
        })
    );
}

#[test]
fn repository_secrets_round_trip() {
    let server = tls_server();
    let config = TempDir::new();
    let repository = server
        .add_repository("admin", "tool", false, None, None, "main")
        .unwrap();
    repository
        .set_actions_public_key(ActionsPublicKeySeed {
            key_id: "ninot-actions-key".to_owned(),
            key: PUBLIC_KEY.to_owned(),
        })
        .unwrap();

    assert_eq!(
        gh(
            &server,
            &config.0,
            &[
                "secret",
                "set",
                "DEPLOY_TOKEN",
                "--repo",
                "admin/tool",
                "--body",
                "s3cret-value",
            ],
        ),
        ""
    );
    assert_eq!(
        gh_json(
            &server,
            &config.0,
            &["secret", "list", "--repo", "admin/tool", "--json", "name"],
        ),
        json!([{ "name": "DEPLOY_TOKEN" }])
    );
    assert_eq!(
        gh_json(
            &server,
            &config.0,
            &[
                "api",
                "repos/admin/tool/actions/secrets",
                "--jq",
                "[.secrets[].name]",
            ],
        ),
        json!(["DEPLOY_TOKEN"])
    );

    gh(
        &server,
        &config.0,
        &["secret", "delete", "DEPLOY_TOKEN", "--repo", "admin/tool"],
    );
    assert_eq!(
        gh_json(
            &server,
            &config.0,
            &["secret", "list", "--repo", "admin/tool", "--json", "name"],
        ),
        json!([])
    );
    assert_eq!(
        gh_json(
            &server,
            &config.0,
            &[
                "api",
                "repos/admin/tool/actions/secrets",
                "--jq",
                ".total_count",
            ],
        ),
        json!(0)
    );
}

#[test]
fn search_repositories_filters_by_owner() {
    let server = tls_server();
    let config = TempDir::new();
    server
        .add_repository(
            "admin",
            "tool",
            false,
            Some("handy widget".to_owned()),
            None,
            "main",
        )
        .unwrap();
    server.add_user("carol");
    server
        .add_repository(
            "carol",
            "handy",
            false,
            Some("handy widget".to_owned()),
            None,
            "main",
        )
        .unwrap();

    let found = gh_json(
        &server,
        &config.0,
        &[
            "search",
            "repos",
            "handy",
            "--owner",
            "admin",
            "--sort",
            "updated",
            "--order",
            "asc",
            "--limit",
            "10",
            "--json",
            "fullName,description",
        ],
    );
    assert_eq!(
        found,
        json!([{ "fullName": "admin/tool", "description": "handy widget" }])
    );
}

#[test]
fn git_blobs_trees_and_commits_round_trip() {
    let server = tls_server();
    let config = TempDir::new();
    let repository = server
        .add_repository("admin", "tool", false, None, None, "main")
        .unwrap();
    let head = repository
        .commit_file(
            "main",
            std::path::Path::new("README.md"),
            b"hello\n",
            "Initial",
        )
        .unwrap();
    let head = head.sha().to_owned();

    std::fs::write(
        config.join("blob.json"),
        r#"{"content":"hello from a blob\n","encoding":"utf-8"}"#,
    )
    .unwrap();
    let blob = gh_json(
        &server,
        &config.0,
        &[
            "api",
            "--method",
            "POST",
            "repos/admin/tool/git/blobs",
            "--input",
            "blob.json",
            "--jq",
            "{sha}",
        ],
    );
    let blob_sha = blob["sha"].as_str().unwrap().to_owned();
    let fetched = gh_json(
        &server,
        &config.0,
        &[
            "api",
            &format!("repos/admin/tool/git/blobs/{blob_sha}"),
            "--jq",
            "{sha, encoding, content, size}",
        ],
    );
    assert_eq!(fetched["sha"], blob_sha);
    assert_eq!(fetched["encoding"], "base64");
    assert_eq!(fetched["size"], 18);
    let encoded: String = fetched["content"]
        .as_str()
        .unwrap()
        .split_whitespace()
        .collect();
    assert_eq!(
        String::from_utf8(STANDARD.decode(encoded).unwrap()).unwrap(),
        "hello from a blob\n"
    );

    std::fs::write(
        config.join("tree.json"),
        format!(
            r#"{{"tree":[{{"path":"note.txt","mode":"100644","type":"blob","sha":"{blob_sha}"}}]}}"#
        ),
    )
    .unwrap();
    let tree = gh_json(
        &server,
        &config.0,
        &[
            "api",
            "--method",
            "POST",
            "repos/admin/tool/git/trees",
            "--input",
            "tree.json",
            "--jq",
            "{sha, path: .tree[0].path, blob: .tree[0].sha}",
        ],
    );
    let tree_sha = tree["sha"].as_str().unwrap().to_owned();
    assert_eq!(tree["path"], "note.txt");
    assert_eq!(tree["blob"], blob_sha);
    assert_eq!(
        gh(
            &server,
            &config.0,
            &[
                "api",
                &format!("repos/admin/tool/git/trees/{tree_sha}"),
                "--jq",
                ".tree[0].path",
            ],
        )
        .trim(),
        "note.txt"
    );

    let parent = gh(
        &server,
        &config.0,
        &[
            "api",
            &format!("repos/admin/tool/git/commits/{head}"),
            "--jq",
            ".tree.sha",
        ],
    );
    let parent = parent.trim().to_owned();
    std::fs::write(
        config.join("commit.json"),
        json!({
            "message": "Empty change",
            "tree": parent,
            "parents": [head],
            "author": {
                "name": "Mona",
                "email": "mona@example.com",
                "date": "2026-01-05T13:13:22+05:00",
            },
        })
        .to_string(),
    )
    .unwrap();
    let commit = gh_json(
        &server,
        &config.0,
        &[
            "api",
            "--method",
            "POST",
            "repos/admin/tool/git/commits",
            "--input",
            "commit.json",
            "--jq",
            "{sha, message, author: .author.name, parent: .parents[0].sha}",
        ],
    );
    let commit_sha = commit["sha"].as_str().unwrap();
    assert_eq!(commit["message"], "Empty change");
    assert_eq!(commit["author"], "Mona");
    assert_eq!(commit["parent"], head);
    assert_eq!(
        gh_json(
            &server,
            &config.0,
            &[
                "api",
                &format!("repos/admin/tool/git/commits/{commit_sha}"),
                "--jq",
                "{sha, message}",
            ],
        ),
        json!({ "sha": commit_sha, "message": "Empty change" })
    );
}

#[test]
fn check_runs_are_created_and_listed() {
    let server = tls_server();
    let config = TempDir::new();
    let repository = server
        .add_repository("admin", "tool", false, None, None, "main")
        .unwrap();
    repository
        .add_installation_with_permissions(
            7,
            None,
            ninot_github::fixtures::InstallationPermissions {
                checks: Some(ninot_github::fixtures::PermissionLevel::Write),
                ..Default::default()
            },
        )
        .unwrap();
    let head = repository
        .commit_file(
            "main",
            std::path::Path::new("README.md"),
            b"hello\n",
            "Initial",
        )
        .unwrap();
    let head = head.sha().to_owned();
    let token = server.add_user("checker").add_token(&[
        "repo",
        "installation:admin/tool",
        "github-app:1",
        "permission:checks:write",
    ]);
    let sha_field = format!("head_sha={head}");
    let created: Value = serde_json::from_str(&gh_as(
        &server,
        &config.0,
        &token,
        &[
            "api",
            "--method",
            "POST",
            "repos/admin/tool/check-runs",
            "-f",
            "name=tests",
            "-f",
            &sha_field,
            "-f",
            "status=in_progress",
            "--jq",
            "{name, status, head_sha}",
        ],
    ))
    .unwrap();
    assert_eq!(
        created,
        json!({ "name": "tests", "status": "in_progress", "head_sha": head })
    );
    assert_eq!(
        gh_json(
            &server,
            &config.0,
            &[
                "api",
                &format!("repos/admin/tool/commits/{head}/check-runs"),
                "--jq",
                "{total: .total_count, names: [.check_runs[].name], shas: [.check_runs[].head_sha]}",
            ],
        ),
        json!({ "total": 1, "names": ["tests"], "shas": [head] })
    );
}

#[test]
fn release_create_delivers_release_and_tag_events() {
    let server = tls_server();
    let config = TempDir::new();
    gh(
        &server,
        &config.0,
        &["repo", "create", "admin/tool", "--public", "--add-readme"],
    );
    std::fs::write(
        config.join("hook.json"),
        r#"{"name":"web","config":{"url":"http://127.0.0.1:9/hook","content_type":"json"},"events":["release","create"]}"#,
    )
    .unwrap();
    let hook = gh(
        &server,
        &config.0,
        &[
            "api",
            "--method",
            "POST",
            "repos/admin/tool/hooks",
            "--input",
            "hook.json",
            "--jq",
            ".id",
        ],
    );
    assert!(!hook.trim().is_empty(), "{hook}");

    let created = gh(
        &server,
        &config.0,
        &[
            "release",
            "create",
            "v1.0",
            "--repo",
            "admin/tool",
            "--title",
            "First",
            "--notes",
            "Ship it",
        ],
    );
    assert!(
        created.trim().ends_with("/admin/tool/releases/tag/v1.0"),
        "{created}"
    );
    assert_eq!(
        gh_json(
            &server,
            &config.0,
            &[
                "api",
                "repos/admin/tool/releases/tags/v1.0",
                "--jq",
                "{name, body, draft, prerelease, tag_name}",
            ],
        ),
        json!({
            "name": "First",
            "body": "Ship it",
            "draft": false,
            "prerelease": false,
            "tag_name": "v1.0",
        })
    );

    let deliveries = server.deliveries();
    let release_actions: Vec<String> = deliveries
        .iter()
        .filter(|delivery| delivery.event == "release")
        .map(|delivery| {
            delivery.payload()["action"]
                .as_str()
                .unwrap_or_default()
                .to_owned()
        })
        .collect();
    assert_eq!(release_actions, ["published".to_owned()]);
    let tagged = deliveries.iter().any(|delivery| {
        delivery.event == "create"
            && delivery.payload()["ref"] == "v1.0"
            && delivery.payload()["ref_type"] == "tag"
    });
    assert!(tagged, "{deliveries:?}");
}
