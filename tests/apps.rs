//! GitHub App authentication and installation access-token protocol.

use ninot_github::Server;
use reqwest::blocking::Client;
use serde_json::json;

#[test]
fn app_jwt_discovers_installation_and_mints_a_repository_scoped_token() {
    let server = Server::start().unwrap();
    server.add_user("alice");
    let repository = server
        .add_repository("alice", "private", true, None, None, "main")
        .unwrap();
    repository
        .add_installation(73)
        .expect("server is still running");

    let app_jwt = "eyJhbGciOiJSUzI1NiJ9.eyJpc3MiOiIxIn0.signature";
    let client = Client::new();
    let installation = client
        .get(format!("{}/repos/alice/private/installation", server.url()))
        .bearer_auth(app_jwt)
        .send()
        .unwrap();
    assert_eq!(installation.status(), 200);
    let installation: serde_json::Value = installation.json().unwrap();
    assert_eq!(installation["id"], 73);
    assert_eq!(installation["account"]["login"], "alice");

    let token_response = client
        .post(format!(
            "{}/app/installations/73/access_tokens",
            server.url()
        ))
        .bearer_auth(app_jwt)
        .json(&json!({}))
        .send()
        .unwrap();
    assert_eq!(token_response.status(), 201);
    let token_response: serde_json::Value = token_response.json().unwrap();
    let access_token = token_response["token"].as_str().unwrap();
    assert!(token_response["expires_at"].as_str().is_some());

    let repository_response = client
        .get(format!("{}/repos/alice/private", server.url()))
        .bearer_auth(access_token)
        .send()
        .unwrap();
    assert_eq!(repository_response.status(), 200);

    repository
        .add_issue(
            1,
            ninot_github::fixtures::IssueSeed {
                title: ninot_github::fixtures::SeedField::present("Issue".to_owned()),
                state: ninot_github::fixtures::SeedField::present("open".to_owned()),
                ..Default::default()
            },
        )
        .expect("issue fixture matches the API model");
    let comment = client
        .post(format!(
            "{}/repos/alice/private/issues/1/comments",
            server.url()
        ))
        .bearer_auth(access_token)
        .json(&json!({"body": "App installation comment"}))
        .send()
        .unwrap();
    assert_eq!(comment.status(), 201);
}

/// An installation access token for `installation`, minted with an App JWT.
fn installation_token(server: &Server, installation: u64) -> String {
    let response: serde_json::Value = Client::new()
        .post(format!(
            "{}/app/installations/{installation}/access_tokens",
            server.url()
        ))
        .bearer_auth("eyJhbGciOiJSUzI1NiJ9.eyJpc3MiOiIxIn0.signature")
        .json(&json!({}))
        .send()
        .unwrap()
        .json()
        .unwrap();
    response["token"].as_str().unwrap().to_owned()
}

/// Status and error message of an authenticated request.
fn send(
    server: &Server,
    token: &str,
    method: reqwest::Method,
    path: &str,
    body: Option<serde_json::Value>,
) -> (u16, serde_json::Value) {
    let mut request = Client::new()
        .request(method, format!("{}{path}", server.url()))
        .bearer_auth(token);
    if let Some(body) = body {
        request = request.json(&body);
    }
    let response = request.send().unwrap();
    let status = response.status().as_u16();
    let text = response.text().unwrap();
    (status, serde_json::from_str(&text).unwrap_or_default())
}

#[test]
fn installation_tokens_show_and_grant_the_installation_permissions() {
    let server = Server::start().unwrap();
    server.add_user("alice");
    let repository = server
        .add_repository("alice", "tool", true, None, None, "main")
        .unwrap();
    repository.add_installation(5).unwrap();
    let response: serde_json::Value = Client::new()
        .post(format!(
            "{}/app/installations/5/access_tokens",
            server.url()
        ))
        .bearer_auth("eyJhbGciOiJSUzI1NiJ9.eyJpc3MiOiIxIn0.signature")
        .json(&json!({}))
        .send()
        .unwrap()
        .json()
        .unwrap();
    assert_eq!(
        response["permissions"],
        json!({
            "checks": "write",
            "contents": "write",
            "issues": "write",
            "metadata": "read",
            "pull_requests": "write",
        })
    );
    let scopes = Client::new()
        .get(format!("{}/repos/alice/tool", server.url()))
        .bearer_auth(response["token"].as_str().unwrap())
        .send()
        .unwrap()
        .headers()["x-oauth-scopes"]
        .to_str()
        .unwrap()
        .to_owned();
    assert!(
        scopes.contains("permission:checks:write") && scopes.contains("permission:metadata:read"),
        "{scopes}"
    );
}

#[test]
fn installation_tokens_need_the_permission_the_github_apps_data_lists() {
    let server = Server::start().unwrap();
    server.add_user("alice");
    let repository = server
        .add_repository("alice", "tool", true, None, None, "main")
        .unwrap();
    repository.add_installation(5).unwrap();
    let token = installation_token(&server, 5);
    let integration = json!("Resource not accessible by integration");

    // repos/create-webhook needs repository_hooks, which the installation lacks.
    let (status, body) = send(
        &server,
        &token,
        reqwest::Method::POST,
        "/repos/alice/tool/hooks",
        Some(json!({"config": {"url": "http://127.0.0.1:9/hook"}})),
    );
    assert_eq!((status, &body["message"]), (403, &integration));
    // users/get-authenticated is not available to installation tokens at all.
    let (status, body) = send(&server, &token, reqwest::Method::GET, "/user", None);
    assert_eq!((status, &body["message"]), (403, &integration));
    // repos/list-workflow-runs-for-repo needs actions.
    let (status, body) = send(
        &server,
        &token,
        reqwest::Method::GET,
        "/repos/alice/tool/actions/runs",
        None,
    );
    assert_eq!((status, &body["message"]), (403, &integration));
    // pulls/list needs pull_requests, which the installation has.
    let (status, _) = send(
        &server,
        &token,
        reqwest::Method::GET,
        "/repos/alice/tool/pulls",
        None,
    );
    assert_eq!(status, 200);
}

#[test]
fn installation_tokens_reach_org_operations_only_with_org_permissions() {
    let server = Server::start().unwrap();
    server.add_user("alice");
    server.add_org("acme", &["alice"]);
    server
        .add_repository("acme", "tool", true, None, None, "main")
        .unwrap()
        .add_installation(5)
        .unwrap();
    let token = installation_token(&server, 5);
    // orgs/list-members needs members, which the installation lacks.
    let (status, body) = send(
        &server,
        &token,
        reqwest::Method::GET,
        "/orgs/acme/members",
        None,
    );
    assert_eq!(
        (status, &body["message"]),
        (403, &json!("Resource not accessible by integration"))
    );
}

#[test]
fn a_secrets_read_grant_reads_but_does_not_write_secrets() {
    let server = Server::start().unwrap();
    server.add_user("alice");
    let repository = server
        .add_repository("alice", "tool", true, None, None, "main")
        .unwrap();
    repository
        .add_installation_with_secrets_permission(
            5,
            Some(ninot_github::fixtures::ActionsSecretsPermission::Read),
        )
        .unwrap();
    repository
        .add_installation_with_secrets_permission(
            6,
            Some(ninot_github::fixtures::ActionsSecretsPermission::Write),
        )
        .unwrap();
    let reader = installation_token(&server, 5);
    let writer = installation_token(&server, 6);
    let none = {
        repository.add_installation(7).unwrap();
        installation_token(&server, 7)
    };
    let list = "/repos/alice/tool/actions/secrets";
    assert_eq!(
        send(&server, &reader, reqwest::Method::GET, list, None).0,
        200
    );
    assert_eq!(
        send(&server, &none, reqwest::Method::GET, list, None).0,
        403
    );
    let delete = "/repos/alice/tool/actions/secrets/MISSING";
    let (status, body) = send(&server, &reader, reqwest::Method::DELETE, delete, None);
    assert_eq!(
        (status, &body["message"]),
        (403, &json!("Resource not accessible by integration"))
    );
    assert_ne!(
        send(&server, &writer, reqwest::Method::DELETE, delete, None).0,
        403
    );
}

#[test]
fn classic_tokens_need_the_repo_scope_for_secrets() {
    let server = Server::start().unwrap();
    let alice = server.add_user("alice");
    server
        .add_repository("alice", "tool", true, None, None, "main")
        .unwrap();
    let list = "/repos/alice/tool/actions/secrets";
    let secrets_only = alice.add_token(&["actions:secrets:read"]);
    assert_eq!(
        send(&server, &secrets_only, reqwest::Method::GET, list, None).0,
        403
    );
    let repo = alice.add_token(&["repo"]);
    assert_eq!(
        send(&server, &repo, reqwest::Method::GET, list, None).0,
        200
    );
}

#[test]
fn installation_secrets_permission_bounds_and_scopes_its_tokens() {
    use ninot_github::fixtures::{ActionsPublicKeySeed, ActionsSecretsPermission};

    let server = Server::start().unwrap();
    server.add_user("alice");
    let repository = server
        .add_repository("alice", "app", true, None, None, "main")
        .unwrap();
    repository
        .add_installation_with_secrets_permission(74, Some(ActionsSecretsPermission::Read))
        .unwrap();
    repository
        .set_actions_public_key(ActionsPublicKeySeed {
            key_id: "kid".to_owned(),
            key: "a2V5".to_owned(),
        })
        .unwrap();
    let app_jwt = "eyJhbGciOiJSUzI1NiJ9.eyJpc3MiOiIxIn0.signature";
    let client = Client::new();
    let mint = |permissions: serde_json::Value| {
        client
            .post(format!(
                "{}/app/installations/74/access_tokens",
                server.url()
            ))
            .bearer_auth(app_jwt)
            .json(&json!({ "permissions": permissions }))
            .send()
            .unwrap()
    };
    assert_eq!(mint(json!({"secrets": "write"})).status(), 422);
    let minted: serde_json::Value = mint(json!({"secrets": "read"})).json().unwrap();
    assert_eq!(minted["permissions"]["secrets"], "read");
    let token = minted["token"].as_str().unwrap();
    let key = client
        .get(format!(
            "{}/repos/alice/app/actions/secrets/public-key",
            server.url()
        ))
        .bearer_auth(token)
        .send()
        .unwrap();
    assert_eq!(key.status(), 200);
    let key: serde_json::Value = key.json().unwrap();
    assert_eq!(key, json!({"key_id": "kid", "key": "a2V5"}));
    let put = client
        .put(format!(
            "{}/repos/alice/app/actions/secrets/TOKEN",
            server.url()
        ))
        .bearer_auth(token)
        .json(&json!({"encrypted_value": "eA==", "key_id": "kid"}))
        .send()
        .unwrap();
    assert_eq!(put.status(), 403);
}

const APP_JWT: &str = "eyJhbGciOiJSUzI1NiJ9.eyJpc3MiOiIxIn0.signature";

#[test]
fn an_app_jwt_lists_the_installations_of_its_app() {
    let server = Server::start().unwrap();
    server.add_user("alice");
    server.add_user("bob");
    for (owner, id, app) in [("alice", 5, 1), ("bob", 6, 1), ("alice", 7, 2)] {
        let name = format!("tool{id}");
        server
            .add_repository(owner, &name, true, None, None, "main")
            .unwrap()
            .add_app_installation(id, app)
            .unwrap();
    }
    let list = |path: &str, token: &str| send(&server, token, reqwest::Method::GET, path, None);

    let (status, body) = list("/app/installations", APP_JWT);
    assert_eq!(status, 200);
    let ids: Vec<_> = body
        .as_array()
        .unwrap()
        .iter()
        .map(|i| i["id"].clone())
        .collect();
    assert_eq!(ids, [json!(5), json!(6)]);
    assert_eq!(body[0]["account"]["login"], "alice");
    assert!(body[0]["permissions"].is_object());

    let (_, since) = list("/app/installations?since=5", APP_JWT);
    assert_eq!(since.as_array().unwrap().len(), 1);
    let (_, paged) = list("/app/installations?per_page=1&page=2", APP_JWT);
    assert_eq!(paged[0]["id"], 6);
    let (_, other_app) = list(
        "/app/installations",
        "eyJhbGciOiJSUzI1NiJ9.eyJpc3MiOiIyIn0.signature",
    );
    assert_eq!(other_app[0]["id"], 7);

    let anonymous = Client::new()
        .get(format!("{}/app/installations", server.url()))
        .send()
        .unwrap();
    assert_eq!(anonymous.status(), 401);
    let token = server.user("alice").unwrap().add_token(&["repo"]);
    assert_eq!(list("/app/installations", &token).0, 403);
}

#[test]
fn an_installation_token_lists_the_repository_it_can_access() {
    let server = Server::start().unwrap();
    server.add_user("alice");
    server
        .add_repository("alice", "tool", true, None, None, "main")
        .unwrap()
        .add_installation(5)
        .unwrap();
    server
        .add_repository("alice", "other", true, None, None, "main")
        .unwrap();
    let token = installation_token(&server, 5);
    let (status, body) = send(
        &server,
        &token,
        reqwest::Method::GET,
        "/installation/repositories",
        None,
    );
    assert_eq!(status, 200);
    assert_eq!(body["total_count"], 1);
    assert_eq!(body["repository_selection"], "selected");
    assert_eq!(body["repositories"][0]["full_name"], "alice/tool");

    let pat = server.user("alice").unwrap().add_token(&["repo"]);
    let (status, _) = send(
        &server,
        &pat,
        reqwest::Method::GET,
        "/installation/repositories",
        None,
    );
    assert_eq!(status, 403);
    let (status, _) = send(
        &server,
        APP_JWT,
        reqwest::Method::GET,
        "/installation/repositories",
        None,
    );
    assert_eq!(status, 403);
}

#[test]
fn a_user_token_lists_the_installations_and_repositories_it_can_access() {
    let server = Server::start().unwrap();
    let alice = server.add_user("alice");
    server.add_user("bob");
    server.add_org("acme", &["alice"]);
    for (owner, name, id, app) in [
        ("alice", "mine", 5, 1),
        ("acme", "shared", 6, 1),
        ("bob", "private", 7, 1),
        ("alice", "elsewhere", 8, 2),
    ] {
        server
            .add_repository(owner, name, true, None, None, "main")
            .unwrap()
            .add_app_installation(id, app)
            .unwrap();
    }
    let token = alice.add_app_token(1);
    let get = |path: &str| send(&server, &token, reqwest::Method::GET, path, None);

    let (status, body) = get("/user/installations");
    assert_eq!(status, 200);
    assert_eq!(body["total_count"], 2);
    let ids: Vec<_> = body["installations"]
        .as_array()
        .unwrap()
        .iter()
        .map(|i| i["id"].clone())
        .collect();
    assert_eq!(ids, [json!(5), json!(6)]);
    assert_eq!(
        get("/user/installations?per_page=1&page=2").1["installations"][0]["id"],
        6
    );

    let (status, body) = get("/user/installations/6/repositories");
    assert_eq!(status, 200);
    assert_eq!(body["total_count"], 1);
    assert_eq!(body["repositories"][0]["full_name"], "acme/shared");
    assert_eq!(body["repositories"][0]["permissions"]["admin"], true);
    // An installation of another account or another app is not the user's to see.
    assert_eq!(get("/user/installations/7/repositories").0, 404);
    assert_eq!(get("/user/installations/8/repositories").0, 404);
    assert_eq!(get("/user/installations/x/repositories").0, 404);

    let pat = alice.add_token(&["repo"]);
    let (status, _) = send(
        &server,
        &pat,
        reqwest::Method::GET,
        "/user/installations",
        None,
    );
    assert_eq!(status, 403);
    let anonymous = Client::new()
        .get(format!("{}/user/installations", server.url()))
        .send()
        .unwrap();
    assert_eq!(anonymous.status(), 401);
}

#[test]
fn installation_permissions_grant_exactly_the_status_and_check_reads_they_name() {
    use ninot_github::fixtures::{InstallationPermissions, PermissionLevel};

    let server = Server::start().unwrap();
    server.add_user("alice");
    let repository = server
        .add_repository("alice", "tool", true, None, None, "main")
        .unwrap();
    let sha = repository
        .commit_file("main", std::path::Path::new("a"), b"a", "a")
        .unwrap()
        .sha()
        .to_owned();
    repository
        .add_installation_with_permissions(
            5,
            None,
            InstallationPermissions {
                statuses: Some(PermissionLevel::Read),
                checks: Some(PermissionLevel::Read),
                ..Default::default()
            },
        )
        .unwrap();
    repository.add_installation(6).unwrap();
    let reader = installation_token(&server, 5);
    let seeded = installation_token(&server, 6);
    let status = format!("/repos/alice/tool/commits/{sha}/status");
    let check_runs = format!("/repos/alice/tool/commits/{sha}/check-runs");
    let get = |token: &str, path: &str| send(&server, token, reqwest::Method::GET, path, None);

    assert_eq!(get(&reader, &status).0, 200);
    assert_eq!(get(&reader, &check_runs).0, 200);
    let (code, body) = get(&seeded, &status);
    assert_eq!(
        (code, &body["message"]),
        (403, &json!("Resource not accessible by integration"))
    );
    let create_check = send(
        &server,
        &reader,
        reqwest::Method::POST,
        "/repos/alice/tool/check-runs",
        Some(json!({"name": "ci", "head_sha": sha})),
    );
    assert_eq!(create_check.0, 403);
    // Pull requests are not in the grant.
    assert_eq!(get(&reader, "/repos/alice/tool/pulls").0, 403);

    let (_, installation) = get(APP_JWT, "/repos/alice/tool/installation");
    assert_eq!(
        installation["permissions"],
        json!({"checks": "read", "metadata": "read", "statuses": "read"})
    );
}

#[test]
fn an_access_token_request_narrows_but_cannot_exceed_the_installation_permissions() {
    use ninot_github::fixtures::{InstallationPermissions, PermissionLevel};

    let server = Server::start().unwrap();
    server.add_user("alice");
    let repository = server
        .add_repository("alice", "tool", true, None, None, "main")
        .unwrap();
    repository
        .add_installation_with_permissions(
            5,
            None,
            InstallationPermissions {
                statuses: Some(PermissionLevel::Read),
                pull_requests: Some(PermissionLevel::Write),
                ..Default::default()
            },
        )
        .unwrap();
    let mint = |permissions: serde_json::Value| {
        send(
            &server,
            APP_JWT,
            reqwest::Method::POST,
            "/app/installations/5/access_tokens",
            Some(json!({ "permissions": permissions })),
        )
    };
    assert_eq!(mint(json!({"statuses": "write"})).0, 422);
    assert_eq!(mint(json!({"actions": "read"})).0, 422);
    let (code, minted) = mint(json!({"statuses": "read"}));
    assert_eq!(code, 201);
    assert_eq!(
        minted["permissions"],
        json!({"metadata": "read", "statuses": "read"})
    );
    let token = minted["token"].as_str().unwrap();
    assert_eq!(
        send(
            &server,
            token,
            reqwest::Method::GET,
            "/repos/alice/tool/pulls",
            None
        )
        .0,
        403
    );
}

#[test]
fn a_read_only_workflows_permission_is_rejected() {
    use ninot_github::fixtures::{InstallationPermissions, PermissionLevel};

    let server = Server::start().unwrap();
    server.add_user("alice");
    let error = server
        .add_repository("alice", "tool", true, None, None, "main")
        .unwrap()
        .add_installation_with_permissions(
            5,
            None,
            InstallationPermissions {
                workflows: Some(PermissionLevel::Read),
                ..Default::default()
            },
        )
        .unwrap_err();
    assert_eq!(error.kind(), std::io::ErrorKind::InvalidInput);
}
