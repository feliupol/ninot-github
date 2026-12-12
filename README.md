# ninot-github

An in-memory, stateful fake of the GitHub REST API, the GraphQL API and git hosting, for
end-to-end tests that must not touch the network or a real account.

A mock returns canned responses. This fake keeps the accounts, repositories, git history,
issues and runs you create, and serves later requests from that state. Creating a
repository, pushing a commit and reading the file back through the contents API all see the
same object. It can also misbehave on purpose, so a client can be tested against latency,
error statuses and dropped connections.

The REST surface comes from GitHub's pinned OpenAPI description. An operation with no
handler answers `501` and `Not implemented by ninot-github: {operationId}`.

## Quick start

[`examples/quickstart.rs`](examples/quickstart.rs) starts a server, adds a user and a token,
creates a repository, commits a file and reads it back. `commit_file` shells out to `git`;
the example prints `skip: git is not installed` when `git` is absent.

```rust
let server = ninot_github::Server::start().expect("start the fake");
let alice = server.add_user("alice");
let token = alice.add_token(&["repo"]);
let repo = server
    .create_repository("alice", "hello", false, None, None, "main")
    .expect("create the repository");
repo.commit_file("main", Path::new("README.md"), b"hello\n", "Initial commit")
    .expect("commit README.md");

let body = reqwest::blocking::Client::new()
    .get(format!("{}/repos/alice/hello/contents/README.md", server.url()))
    .header("Authorization", format!("token {token}"))
    .header("Accept", "application/vnd.github.raw")
    .send()
    .expect("GET the file")
    .error_for_status()
    .expect("contents status")
    .text()
    .expect("contents body");
assert_eq!(body, "hello\n");
```

From another process, run `ninot-github serve [--host IP] [--port PORT] [--tls]`,
which prints the URL, an admin token, and the CA certificate path when TLS is enabled.

The server listens on loopback by default. To expose it from a container, set
an explicit bind address:

```sh
docker build -t ninot-github .
docker run --rm --name ninot-github -p 127.0.0.1:8482:8482 ninot-github
docker logs ninot-github # prints the URL, admin token, and local CA path
```

The included Dockerfile builds the pinned Rust source into a small Debian
runtime image and starts HTTPS on port 8482. The generated CA path is inside
the container; copy it out with `docker cp` to trust it from another container
or the host.

## Object model

```text
Server
├── User
├── Org
│   ├── Team
│   └── Runner
└── Repository
    ├── Issue
    ├── PullRequest
    │   └── Review
    ├── Commit
    ├── WorkflowRun
    ├── WorkflowJob
    ├── ActionsSecret
    └── Project
```

`Server` starts the fake. `add_user`, `add_org` and `create_repository` return handles;
`user`, `org`, `repository` and `runner` look up ones that already exist. A repository
handle creates and fetches its issues, pull requests, commits, workflow runs, jobs, Actions
secrets and projects. The same types are re-exported from the crate root, except
`WorkflowJob` and `ActionsSecret`, which live in [`server`](src/server/mod.rs).

## Git hosting

Each repository is a real git repository served over smart HTTP at
`{url}/{owner}/{repo}.git`. Authenticate with Basic auth, username `x-access-token` and the
token as the password. [`Repository::commit_file`](src/server/seed.rs) writes a commit through
`git` on a fixture path when the test does not want to drive a work tree.

## Fault injection

[`Server::add_fault`](src/server/mod.rs) installs a [`Rule`](src/faults.rs) of a [`Target`](src/faults.rs)
and a [`Fault`](src/faults.rs). Targets are every request, one `operationId`, a git service
(`upload-pack` or `receive-pack`), or a path prefix. Faults are a delay, an HTTP status, a
secondary rate limit, a dropped connection, or a truncated body. `clear_faults` removes the
rules, `seed_faults` restarts the random sequence, and `applied_faults` lists what fired.
See [`examples/faults.rs`](examples/faults.rs).

A `Fault::Respond` rule answers with a status, headers and body of its own, such as a `200` with an
HTML body or a `429` with `Retry-After`:

```json
{"target": "any", "fault": {"respond": {"status": 429, "headers": {"retry-after": "7"}, "body": "{\"message\":\"slow down\"}"}}}
```

`content_type` defaults to `application/json; charset=utf-8`.

## Fixture state

Seed and inspect the fake through the Rust handles of `Server` or the `ninot_github` Python
models; the simulated service's network surface carries only GitHub's own protocol. Each
fixture operation has both forms: `Server::add_fault` and `add_fault`, `add_user` and
`User::add_token` / `User::add_app_token`, `add_org`, `add_repository`,
`Repository::add_installation_with_permissions` / `add_installation(..., app_id=..., permissions=...)`,
`Repository::add_release` and `ReleaseSeed`, `Server::add_oauth_app`, and `Server::deliveries`.

## GitHub Apps and OAuth

An App JWT lists its installations (`GET /app/installations`, filtered by the `iss` claim, with
`since`) and finds one by repository. An installation grants the repository permissions it was
seeded with (`InstallationPermissions`), and its tokens reach only the operations GitHub's App
permissions data allows for them; a token request may narrow, but not exceed, that grant.
`GET /installation/repositories` serves an installation access token. A user access token,
issued by the OAuth flow below or by `User::add_app_token`, lists the
installations of its app that the user owns, administers or collaborates on
(`GET /user/installations`, `GET /user/installations/{id}/repositories`); any other token gets `403`.

The OAuth web flow lives at the server root, as it does on github.com. Register the app's
credentials first with `Server::add_oauth_app`.

- `GET /login/oauth/authorize?client_id=...&redirect_uri=...&state=...` approves at once as the
  user named by `login` (the `admin` user when absent) and redirects with `302` to
  `redirect_uri?code=...&state=...`. `redirect_uri` is required.
- `POST /login/oauth/access_token` with `client_id`, `client_secret`, `code` and optionally
  `redirect_uri` (form, JSON or query) answers `access_token`, `scope` and `token_type` as a
  form-encoded body, or as JSON with `Accept: application/json`. A code is single-use. Failures
  answer `200` with `error` (`incorrect_client_credentials`, `bad_verification_code`,
  `redirect_uri_mismatch`), `error_description` and `error_uri`. Tokens do not expire and there
  is no refresh token.

To point a client at the fake, set its OAuth base URL to the server URL (for example
`http://127.0.0.1:PORT`), so that it requests `{url}/login/oauth/authorize` and
`{url}/login/oauth/access_token`; point its API base URL at `{url}` or `{url}/api/v3`.

## Rate limits and the clock

The default limits are GitHub's: core 5000 per hour authenticated and 60 anonymous, search
30 and 10 per minute, GraphQL 5000 and 0 per hour, 100 requests in flight, and 80
content-creating REST requests per minute. Set them with
`Options { rate_limits, .. }`. A client over the concurrent or content-creation cap gets a
secondary rate limit (`403` and `retry-after`). [`Server::advance_clock`](src/server/mod.rs)
expires windows without waiting.

## Webhooks

`POST /repos/{owner}/{repo}/hooks` creates a hook. Deliveries are POSTed to its URL and, when
the hook has a secret, signed with `X-Hub-Signature-256` (HMAC-SHA256, `sha256=` prefix).
[`Server::deliveries`](src/server/mod.rs) returns them; `wait_for_deliveries` waits until enough
have finished.

## GitHub CLI over TLS

`serve --tls` (or `Options { tls: true, .. }`) serves HTTPS from a fresh local CA.
`Server::ca_cert_path` is that certificate. On Unix, `gh` trusts it through the environment:

```sh
GH_HOST=127.0.0.1:PORT GH_ENTERPRISE_TOKEN=TOKEN \
  SSL_CERT_FILE=CA GIT_SSL_CAINFO=CA gh repo list
```

On Windows `gh` reads the system certificate store and ignores `SSL_CERT_FILE`. The `gh_cli`
tests are Unix-only for that reason.

## GraphQL

`POST /graphql` and `POST /api/graphql` serve the published schema and require a token. A
field listed in the resolver table is computed. Any other field reads the same-named key of
its parent object and, when that key is absent, returns
`Not implemented by ninot-github: Type.field`.

## Actions runner

A registered self-hosted runner can take a job queued with
[`Repository::queue_script_job`](src/server/seed.rs). Registration uses the registration-token
endpoint, and the runner's own calls are served under `/_services/`. The runner drops the
port of its `--url`, so it has to reach the fake on port 443.
[`examples/orgs_and_runners.rs`](examples/orgs_and_runners.rs) creates an organization, a
team and a runner.

## Repository setup

A repository administrator can set its topics, its Actions permissions, deployment
environments and rulesets. An environment keeps user reviewers, `prevent_self_review`, the
deployment branch policy, custom branch and tag policies, and secrets. Its secrets key is
derived from the repository and environment ids, so `gh secret set --env` can seal values to
it; nothing can decrypt them. Rulesets are stored and served back, not enforced on push. Team
reviewers are refused with `422`.

`GET /repos/{owner}/{repo}/git/refs[/{prefix}]`, which the pinned description no longer lists,
answers like list-matching-refs: `409 Git Repository is empty.` for a repository without refs.

[`Org::set_plan`](src/server/seed/plan.rs) gives an organization a billing plan, shown to its
owners in `GET /orgs/{org}`. On its private repositories, `free` refuses rulesets with `403
Upgrade to GitHub Pro or make this repository public to enable this feature.`, and every plan
but `enterprise` refuses required reviewers with a `422` naming the billing plan; environments
themselves exist on every plan. Public repositories, and organizations without a plan, have no
limits.

## Python package

[`python/`](python/) is a PyO3 binding of the same handles (`Server`, `User`, `Org`, `Team`,
`Runner`, `Repository` and the repository resources). `pip install ./python` or
`maturin develop` builds it. Usage and the pytest plugin are in
[python/README.md](python/README.md).

<!-- doc-gen completion -->

## Status

REST operations: 287 / 1294 (22.2%).

| Tag | Implemented | Total | % |
| --- | ---: | ---: | ---: |
| actions | 80 | 200 | 40.0% |
| activity | 0 | 34 | 0.0% |
| agent-automations | 0 | 19 | 0.0% |
| agent-merge | 0 | 3 | 0.0% |
| agent-tasks | 0 | 5 | 0.0% |
| agents | 0 | 30 | 0.0% |
| apps | 6 | 37 | 16.2% |
| billing | 0 | 13 | 0.0% |
| campaigns | 0 | 5 | 0.0% |
| checks | 12 | 12 | 100.0% |
| classroom | 0 | 6 | 0.0% |
| code-quality | 0 | 4 | 0.0% |
| code-scanning | 0 | 25 | 0.0% |
| code-security | 0 | 20 | 0.0% |
| codes-of-conduct | 0 | 2 | 0.0% |
| codespaces | 0 | 48 | 0.0% |
| copilot | 0 | 44 | 0.0% |
| copilot-spaces | 0 | 28 | 0.0% |
| credentials | 0 | 1 | 0.0% |
| dependabot | 0 | 27 | 0.0% |
| dependency-graph | 0 | 5 | 0.0% |
| emojis | 0 | 1 | 0.0% |
| gists | 2 | 20 | 10.0% |
| git | 13 | 13 | 100.0% |
| gitignore | 0 | 2 | 0.0% |
| hosted-compute | 0 | 6 | 0.0% |
| interactions | 0 | 16 | 0.0% |
| issues | 40 | 66 | 60.6% |
| licenses | 0 | 3 | 0.0% |
| markdown | 0 | 2 | 0.0% |
| meta | 3 | 5 | 60.0% |
| migrations | 0 | 22 | 0.0% |
| oidc | 0 | 8 | 0.0% |
| orgs | 11 | 116 | 9.5% |
| packages | 0 | 27 | 0.0% |
| private-registries | 0 | 6 | 0.0% |
| projects | 0 | 26 | 0.0% |
| pulls | 27 | 36 | 75.0% |
| rate-limit | 1 | 1 | 100.0% |
| reactions | 12 | 15 | 80.0% |
| repos | 47 | 204 | 23.0% |
| search | 7 | 7 | 100.0% |
| secret-scanning | 0 | 23 | 0.0% |
| security-advisories | 0 | 14 | 0.0% |
| teams | 15 | 32 | 46.9% |
| users | 11 | 55 | 20.0% |

GitHub CLI leaf commands: 80 / 210 (38.1%).

GraphQL resolvers: 76 / 5697 schema fields (1.3%). The published schema is served. A field without a resolver reads the same-named key of its parent object and returns the error `Not implemented by ninot-github: Type.field` when that key is absent.

Python bindings: 74 / 85 public methods.

| Type | Exposed | Total | Missing |
| --- | ---: | ---: | --- |
| ActionsSecret | 3 | 3 | none |
| Commit | 3 | 3 | none |
| Issue | 2 | 2 | none |
| Org | 5 | 5 | none |
| Project | 3 | 3 | none |
| PullRequest | 8 | 8 | none |
| Repository | 17 | 25 | `add_actions_cache`, `add_app_installation`, `add_app_installation_with_secrets_permission`, `add_artifact`, `add_installation_with_permissions`, `add_installation_with_secrets_permission`, `commit_file_by`, `queue_script_job` |
| Review | 2 | 2 | none |
| Runner | 2 | 2 | none |
| Server | 21 | 24 | `hits`, `wait`, `wait_for_deliveries` |
| Team | 2 | 2 | none |
| User | 4 | 4 | none |
| WorkflowRun | 2 | 2 | none |

<!-- end-doc-gen -->

## Build and test

```sh
cargo fmt --all -- --check
cargo clippy --all-targets --workspace -- -D warnings -A unfulfilled_lint_expectations
cargo test --all-targets --workspace --exclude ninot-github-python
cargo build --examples
```

The Python package is tested with `maturin develop -m python/Cargo.toml` and
`pytest -q python/tests`.

## Behaviour references

The OpenAPI description fixes paths, parameters and response shapes. Anything it leaves open
needs a source, because it is GitHub's behaviour and not ours to invent. That covers which of the
documented statuses a handler returns, derived fields (such as `mergeable_state` or
`reviewDecision`), ordering, permission rules and validation messages. Code that decides one of
these has a comment with a `Source:` line naming where the behaviour comes from:

- a docs.github.com page, with its anchor:
  `Source: <https://docs.github.com/en/rest/pulls/pulls#merge-a-pull-request>`
- an OpenAPI operation and status: `Source: OpenAPI pulls/merge 405`
- the GitHub CLI at a pinned tag, for behaviour a client depends on:
  `Source: cli/cli v2.101.0 pkg/cmd/pr/merge/http.go:89`

Put the comment on the item, or on the statement when the item has more than one such choice.
If you cannot find a source, do not invent the behaviour. Leave it out, or ask in the pull
request.

## Vendored references

The fake builds on copies of GitHub's published descriptions. Each is pinned to an upstream
commit or content digest, recorded in a pin file next to it:

| Reference | Upstream | Pin |
| --- | --- | --- |
| `spec/api.github.com.json` | github/rest-api-description | `spec/SOURCE` |
| `spec/schema.docs.graphql` | docs.github.com public GraphQL schema | `spec/GRAPHQL_SOURCE` (SHA-256) |
| `spec/webhooks/` | octokit/webhooks payload schemas | `spec/webhooks/SOURCE` |
| `tests/fixtures/octokit/` | octokit/fixtures api.github.com recordings | `tests/fixtures/octokit/SOURCE` |

## License

MIT
