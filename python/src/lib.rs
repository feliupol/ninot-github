//! Thin Python bindings for Ninot GitHub's Rust-backed fixture resources.

#![allow(clippy::useless_conversion)]

use std::collections::BTreeMap;

use ninot_github::faults::Rule;
use ninot_github::fixtures;
use ninot_github::server::{
    ActionsSecret as RustActionsSecret, Commit as RustCommit, Issue as RustIssue, Options,
    Org as RustOrg, Project as RustProject, PullRequest as RustPullRequest,
    Repository as RustRepository, Review as RustReview, Runner as RustRunner, Server as RustServer,
    Team as RustTeam, User as RustUser, WorkflowRun as RustWorkflowRun,
};
use pyo3::exceptions::{PyRuntimeError, PyValueError};
use pyo3::prelude::*;
use serde::de::DeserializeOwned;

/// A running GitHub HTTP and Git server.
#[pyclass]
pub struct Server {
    inner: Option<RustServer>,
}

/// A repository that owns its issue, pull-request, commit, workflow and project fixtures.
#[pyclass]
pub struct Repository {
    inner: RustRepository,
}

/// An issue that owns its comments.
#[pyclass]
pub struct Issue {
    inner: RustIssue,
}

/// A pull request that owns its reviews and comments.
#[pyclass]
pub struct PullRequest {
    inner: RustPullRequest,
}

/// A review that owns its pull request fixture.
#[pyclass]
pub struct Review {
    inner: RustReview,
}

/// A workflow run that owns its job logs.
#[pyclass]
pub struct WorkflowRun {
    inner: RustWorkflowRun,
}

/// Encrypted Actions secret fixture owned by a repository.
#[pyclass]
pub struct ActionsSecret {
    inner: RustActionsSecret,
}

/// A Git commit that owns its status and check-run fixtures.
#[pyclass]
pub struct Commit {
    inner: RustCommit,
}

/// A GitHub Projects v2 board that owns its fields and items.
#[pyclass]
pub struct Project {
    inner: RustProject,
}

/// A user fixture handle.
#[pyclass]
pub struct User {
    inner: RustUser,
}

/// An organization fixture handle.
#[pyclass]
pub struct Org {
    inner: RustOrg,
}

/// A team fixture handle.
#[pyclass]
pub struct Team {
    inner: RustTeam,
}

/// A self-hosted Actions runner fixture handle.
#[pyclass]
pub struct Runner {
    inner: RustRunner,
}

#[pymethods]
impl Server {
    /// Start a local GitHub-compatible HTTP server.
    #[new]
    #[pyo3(signature = (tls = false))]
    fn new(tls: bool) -> PyResult<Self> {
        let options = Options {
            tls,
            ..Default::default()
        };
        let inner = RustServer::start_with(options)
            .map_err(|error| PyRuntimeError::new_err(error.to_string()))?;
        Ok(Self { inner: Some(inner) })
    }

    /// The API base URL.
    #[getter]
    fn url(&self) -> PyResult<&str> {
        self.inner
            .as_ref()
            .map(RustServer::url)
            .ok_or_else(|| PyRuntimeError::new_err("server was stopped"))
    }

    /// Token for the built-in administrator account.
    #[getter]
    fn admin_token(&self) -> PyResult<&str> {
        self.inner
            .as_ref()
            .map(RustServer::admin_token)
            .ok_or_else(|| PyRuntimeError::new_err("server was stopped"))
    }

    /// Path to the local certificate authority, or `None` when TLS is disabled.
    #[getter]
    fn ca_cert_path(&self) -> PyResult<Option<String>> {
        self.inner
            .as_ref()
            .map(|server| {
                server
                    .ca_cert_path()
                    .map(|path| path.to_string_lossy().to_string())
            })
            .ok_or_else(|| PyRuntimeError::new_err("server was stopped"))
    }

    /// Adds a user and returns a handle for seeding its fixture state.
    fn add_user(&self, login: &str) -> PyResult<User> {
        Ok(User {
            inner: self.server()?.add_user(login),
        })
    }

    /// Returns a handle for an existing user, or `None` when it is absent.
    fn user(&self, login: &str) -> PyResult<Option<User>> {
        Ok(self.server()?.user(login).map(|inner| User { inner }))
    }

    /// Adds an organization whose members administer its repositories, and returns a handle.
    fn add_org(&self, login: &str, members: Vec<String>) -> PyResult<Org> {
        let member_refs = members.iter().map(String::as_str).collect::<Vec<_>>();
        Ok(Org {
            inner: self.server()?.add_org(login, &member_refs),
        })
    }

    /// Returns a handle for an existing organization, or `None` when it is absent.
    fn org(&self, login: &str) -> PyResult<Option<Org>> {
        Ok(self.server()?.org(login).map(|inner| Org { inner }))
    }

    /// Creates an empty repository and returns the handle that owns its fixtures.
    #[pyo3(signature = (owner, name, private = false, *, description = None, language = None, default_branch = "main"))]
    fn add_repository(
        &self,
        owner: &str,
        name: &str,
        private: bool,
        description: Option<String>,
        language: Option<String>,
        default_branch: &str,
    ) -> PyResult<Repository> {
        let inner = self
            .server()?
            .add_repository(owner, name, private, description, language, default_branch)
            .map_err(|error| PyRuntimeError::new_err(error.to_string()))?;
        Ok(Repository { inner })
    }

    /// Returns a handle for an existing repository, or `None` when it is absent.
    fn repository(&self, owner: &str, name: &str) -> PyResult<Option<Repository>> {
        Ok(self
            .server()?
            .repository(owner, name)
            .map(|inner| Repository { inner }))
    }

    /// Installs a typed fault rule in the HTTP path.
    fn add_fault(&self, rule: &Bound<'_, PyAny>) -> PyResult<()> {
        let rule: Rule = extract_seed(rule.py(), rule)?;
        self.server()?.add_fault(rule);
        Ok(())
    }

    /// Clears configured fault rules and their history.
    fn clear_faults(&self) -> PyResult<()> {
        self.server()?.clear_faults();
        Ok(())
    }

    /// Resets the random sequence used by probabilistic fault rules.
    fn seed_faults(&self, seed: u64) -> PyResult<()> {
        self.server()?.seed_faults(seed);
        Ok(())
    }

    /// Returns fault applications in request order as typed mapping-shaped records.
    fn applied_faults<'py>(&self, py: Python<'py>) -> PyResult<Vec<Bound<'py, PyAny>>> {
        let json = pyo3::types::PyModule::import_bound(py, "json")?;
        self.server()?
            .applied_faults()
            .into_iter()
            .map(|fault| {
                let encoded = serde_json::to_string(&fault)
                    .map_err(|error| PyRuntimeError::new_err(error.to_string()))?;
                json.call_method1("loads", (encoded,))
            })
            .collect()
    }

    /// Registers the OAuth credentials of GitHub App `app_id`, which the web flow checks.
    fn add_oauth_app(&self, client_id: &str, client_secret: &str, app_id: u64) -> PyResult<()> {
        self.server()?
            .add_oauth_app(client_id, client_secret, app_id);
        Ok(())
    }

    /// Every webhook delivery so far, oldest first, optionally of one event.
    #[pyo3(signature = (event = None))]
    fn deliveries<'py>(
        &self,
        py: Python<'py>,
        event: Option<&str>,
    ) -> PyResult<Vec<Bound<'py, PyAny>>> {
        let json = pyo3::types::PyModule::import_bound(py, "json")?;
        self.server()?
            .deliveries()
            .into_iter()
            .filter(|delivery| event.is_none_or(|event| delivery.event == event))
            .map(|delivery| {
                let encoded = serde_json::json!({
                    "id": delivery.id,
                    "guid": delivery.guid,
                    "hook_id": delivery.hook_id,
                    "repository_id": delivery.repository_id,
                    "event": delivery.event,
                    "url": delivery.url,
                    "headers": delivery.headers.pairs().into_iter().collect::<std::collections::BTreeMap<_, _>>(),
                    "payload": delivery.payload(),
                    "delivered_at": delivery.delivered_at,
                    "status_code": delivery.status_code,
                    "error": delivery.error,
                    "duration_ms": delivery.duration_ms,
                    "finished": delivery.finished(),
                });
                json.call_method1("loads", (encoded.to_string(),))
            })
            .collect()
    }

    /// Advances the rate-limit clock without waiting.
    fn advance_clock(&self, milliseconds: u64) -> PyResult<()> {
        self.server()?
            .advance_clock(std::time::Duration::from_millis(milliseconds));
        Ok(())
    }

    /// Starts recording HTTP requests.
    fn start_profile(&self) -> PyResult<()> {
        self.server()?.start_profile();
        Ok(())
    }

    /// Whether HTTP profiling is active.
    #[getter]
    fn is_recording(&self) -> PyResult<bool> {
        Ok(self.server()?.is_recording())
    }

    /// Stops profiling and returns request, route, byte-count and timing records.
    fn stop_profile<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        let profile = self.server()?.stop_profile();
        let hits = profile
            .hits()
            .iter()
            .map(|hit| {
                serde_json::json!({
                    "method": hit.method, "path": hit.path, "query": hit.query,
                    "request": hit.request(), "label": hit.label, "status": hit.status,
                    "request_bytes": hit.request_bytes, "response_bytes": hit.response_bytes,
                    "duration_ms": hit.duration.as_millis()
                })
            })
            .collect::<Vec<_>>();
        let labels = profile
            .by_label()
            .iter()
            .map(|stats| {
                serde_json::json!({
                    "label": stats.label, "count": stats.count, "total_ms": stats.total.as_millis()
                })
            })
            .collect::<Vec<_>>();
        let repeats = profile
            .repeats()
            .iter()
            .map(|repeat| {
                serde_json::json!({
                    "request": repeat.request, "count": repeat.count
                })
            })
            .collect::<Vec<_>>();
        as_python_value(
            py,
            &serde_json::json!({
                "requests": hits.len(), "hits": hits, "labels": labels, "repeats": repeats
            }),
        )
    }

    /// Stops the server.
    fn stop(&mut self) {
        self.inner = None;
    }

    /// Enters a server context.
    fn __enter__(slf: PyRef<Self>) -> PyRef<Self> {
        slf
    }

    /// Stops the server when leaving its context.
    #[pyo3(signature = (_exc_type=None, _exc_val=None, _exc_tb=None))]
    fn __exit__(
        &mut self,
        _exc_type: Option<&Bound<PyAny>>,
        _exc_val: Option<&Bound<PyAny>>,
        _exc_tb: Option<&Bound<PyAny>>,
    ) {
        self.stop();
    }
}

impl Server {
    fn server(&self) -> PyResult<&RustServer> {
        self.inner
            .as_ref()
            .ok_or_else(|| PyRuntimeError::new_err("server was stopped"))
    }
}

#[pymethods]
impl Repository {
    /// Repository owner login.
    #[getter]
    fn owner(&self) -> &str {
        self.inner.owner()
    }

    /// Repository name.
    #[getter]
    fn name(&self) -> &str {
        self.inner.name()
    }

    /// Returns a handle for an existing issue, or `None` when it is absent.
    fn issue(&self, number: u64) -> PyResult<Option<Issue>> {
        Ok(self
            .inner
            .issue(number)
            .map_err(|error| PyRuntimeError::new_err(error.to_string()))?
            .map(|inner| Issue { inner }))
    }

    /// Returns a handle for an existing pull request, or `None` when it is absent.
    fn pull_request(&self, number: u64) -> PyResult<Option<PullRequest>> {
        Ok(self
            .inner
            .pull_request(number)
            .map_err(|error| PyRuntimeError::new_err(error.to_string()))?
            .map(|inner| PullRequest { inner }))
    }

    /// Commits bytes to a branch and returns the resulting Git commit handle.
    ///
    /// `author` and `committer` are `GitIdentitySeed` values; a missing committer is the author.
    /// Open pull requests whose head is `branch` move to the new commit.
    #[pyo3(signature = (branch, path, content, message, *, author=None, committer=None))]
    fn commit_file(
        &self,
        branch: &str,
        path: &str,
        content: &[u8],
        message: &str,
        author: Option<&Bound<'_, PyAny>>,
        committer: Option<&Bound<'_, PyAny>>,
    ) -> PyResult<Commit> {
        let author = author
            .map(|seed| extract_seed::<fixtures::GitIdentitySeed>(seed.py(), seed))
            .transpose()?;
        let committer = committer
            .map(|seed| extract_seed::<fixtures::GitIdentitySeed>(seed.py(), seed))
            .transpose()?;
        let inner = self
            .inner
            .commit_file_by(
                branch,
                std::path::Path::new(path),
                content,
                message,
                author.as_ref(),
                committer.as_ref(),
            )
            .map_err(|error| PyRuntimeError::new_err(error.to_string()))?;
        Ok(Commit { inner })
    }

    /// Copies an upstream repository's Git refs and objects into this fork.
    fn fork_from(&self, upstream: &Repository) -> PyResult<()> {
        self.inner
            .fork_from(&upstream.inner)
            .map_err(|error| PyRuntimeError::new_err(error.to_string()))
    }

    /// Returns the fixture handle for a commit SHA in this repository.
    fn commit(&self, sha: &str) -> PyResult<Commit> {
        let inner = self
            .inner
            .commit(sha)
            .map_err(|error| PyRuntimeError::new_err(error.to_string()))?;
        Ok(Commit { inner })
    }

    /// Seeds the GitHub App installation associated with this repository.
    ///
    /// `permissions` replaces the default grant; `secrets_permission` sets `secrets` on it.
    #[pyo3(signature = (installation_id, secrets_permission = None, app_id = None, permissions = None))]
    fn add_installation(
        &self,
        py: Python<'_>,
        installation_id: u64,
        secrets_permission: Option<&str>,
        app_id: Option<u64>,
        permissions: Option<&Bound<'_, PyAny>>,
    ) -> PyResult<()> {
        let secrets = match secrets_permission {
            None => None,
            Some("read") => Some(fixtures::PermissionLevel::Read),
            Some("write") => Some(fixtures::PermissionLevel::Write),
            Some(other) => {
                return Err(PyValueError::new_err(format!(
                    "unknown Actions secrets permission {other:?}; expected 'read' or 'write'"
                )));
            }
        };
        let mut granted = match permissions {
            None => fixtures::InstallationPermissions::SEEDED,
            Some(permissions) => extract_seed(py, permissions)?,
        };
        if let Some(secrets) = secrets {
            if granted.secrets.is_some_and(|level| level != secrets) {
                return Err(PyValueError::new_err(
                    "secrets_permission conflicts with permissions['secrets']",
                ));
            }
            granted.secrets = Some(secrets);
        }
        self.inner
            .add_installation_with_permissions(installation_id, app_id, granted)
            .map_err(|error| match error.kind() {
                std::io::ErrorKind::InvalidInput => PyValueError::new_err(error.to_string()),
                _ => PyRuntimeError::new_err(error.to_string()),
            })
    }

    /// Seeds the public key used for repository Actions secrets.
    fn set_actions_public_key(&self, py: Python<'_>, seed: &Bound<'_, PyAny>) -> PyResult<()> {
        let seed: fixtures::ActionsPublicKeySeed = extract_seed(py, seed)?;
        self.inner
            .set_actions_public_key(seed)
            .map_err(|error| PyValueError::new_err(error.to_string()))
    }

    /// Seeds an existing encrypted secret using this repository's public key.
    fn add_actions_secret(
        &self,
        py: Python<'_>,
        seed: &Bound<'_, PyAny>,
    ) -> PyResult<ActionsSecret> {
        let seed: fixtures::ActionsSecretSeed = extract_seed(py, seed)?;
        let inner = self
            .inner
            .add_actions_secret(seed)
            .map_err(|error| PyValueError::new_err(error.to_string()))?;
        Ok(ActionsSecret { inner })
    }

    /// Returns a fixture handle for a stored secret without exposing it through REST reads.
    fn actions_secret(&self, name: &str) -> PyResult<Option<ActionsSecret>> {
        Ok(self
            .inner
            .actions_secret(name)
            .map_err(|error| PyValueError::new_err(error.to_string()))?
            .map(|inner| ActionsSecret { inner }))
    }

    /// Controls whether pull-request auto-merge is enabled for this repository.
    fn set_auto_merge_allowed(&self, allowed: bool) -> PyResult<()> {
        self.inner
            .set_auto_merge_allowed(allowed)
            .map_err(|error| PyRuntimeError::new_err(error.to_string()))
    }

    /// Creates an issue from a sparse typed seed.
    fn add_issue(&self, py: Python<'_>, number: u64, seed: &Bound<'_, PyAny>) -> PyResult<Issue> {
        let seed: fixtures::IssueSeed = extract_seed(py, seed)?;
        let inner = self
            .inner
            .add_issue(number, seed)
            .map_err(|error| PyValueError::new_err(error.to_string()))?;
        Ok(Issue { inner })
    }

    /// Seeds a release and its assets from a typed seed, and returns the release id.
    fn add_release(&self, py: Python<'_>, seed: &Bound<'_, PyAny>) -> PyResult<u64> {
        let seed: fixtures::ReleaseSeed = extract_seed(py, seed)?;
        self.inner
            .add_release(seed)
            .map_err(|error| PyValueError::new_err(error.to_string()))
    }

    /// Creates a pull request from a sparse typed seed.
    fn add_pull_request(
        &self,
        py: Python<'_>,
        number: u64,
        seed: &Bound<'_, PyAny>,
    ) -> PyResult<PullRequest> {
        let seed: fixtures::PullRequestSeed = extract_seed(py, seed)?;
        let inner = self
            .inner
            .add_pull_request(number, seed)
            .map_err(|error| PyValueError::new_err(error.to_string()))?;
        Ok(PullRequest { inner })
    }

    /// Creates an Actions workflow run and its jobs from typed sparse seeds.
    fn add_workflow_run(
        &self,
        py: Python<'_>,
        seed: &Bound<'_, PyAny>,
        jobs: &Bound<'_, PyAny>,
    ) -> PyResult<WorkflowRun> {
        let seed: fixtures::WorkflowRunSeed = extract_seed(py, seed)?;
        let jobs: Vec<fixtures::JobSeed> = extract_seed(py, jobs)?;
        let inner = self
            .inner
            .add_workflow_run(seed, jobs)
            .map_err(|error| PyValueError::new_err(error.to_string()))?;
        Ok(WorkflowRun { inner })
    }

    /// Creates a Projects v2 board owned by this repository.
    fn add_project(&self, title: &str) -> PyResult<Project> {
        let inner = self
            .inner
            .add_project(title)
            .map_err(|error| PyRuntimeError::new_err(error.to_string()))?;
        Ok(Project { inner })
    }
}

#[pymethods]
impl Issue {
    /// Issue number.
    #[getter]
    fn number(&self) -> u64 {
        self.inner.number()
    }

    /// Adds a comment to this issue.
    fn add_comment(&self, py: Python<'_>, seed: &Bound<'_, PyAny>) -> PyResult<()> {
        let seed = extract_seed::<fixtures::IssueCommentSeed>(py, seed)?;
        self.inner
            .add_comment(seed)
            .map_err(|error| PyValueError::new_err(error.to_string()))
    }
}

#[pymethods]
impl PullRequest {
    /// Pull-request number.
    #[getter]
    fn number(&self) -> u64 {
        self.inner.number()
    }

    /// Adds a review to this pull request.
    fn add_review(&self, py: Python<'_>, seed: &Bound<'_, PyAny>) -> PyResult<Review> {
        let seed = extract_seed::<fixtures::ReviewSeed>(py, seed)?;
        let inner = self
            .inner
            .add_review(seed)
            .map_err(|error| PyValueError::new_err(error.to_string()))?;
        Ok(Review { inner })
    }

    /// Adds an issue comment to this pull request.
    fn add_issue_comment(&self, py: Python<'_>, seed: &Bound<'_, PyAny>) -> PyResult<()> {
        let seed = extract_seed::<fixtures::IssueCommentSeed>(py, seed)?;
        self.inner
            .add_issue_comment(seed)
            .map_err(|error| PyValueError::new_err(error.to_string()))
    }

    /// Adds a review comment to this pull request.
    fn add_review_comment(&self, py: Python<'_>, seed: &Bound<'_, PyAny>) -> PyResult<()> {
        let seed = extract_seed::<fixtures::ReviewCommentSeed>(py, seed)?;
        self.inner
            .add_review_comment(seed)
            .map_err(|error| PyValueError::new_err(error.to_string()))
    }

    /// Adds a GraphQL review thread and returns its node id.
    fn add_review_thread(&self, py: Python<'_>, seed: &Bound<'_, PyAny>) -> PyResult<String> {
        let seed = extract_seed::<fixtures::ReviewThreadSeed>(py, seed)?;
        self.inner
            .add_review_thread(seed)
            .map_err(|error| PyValueError::new_err(error.to_string()))
    }

    /// Sets the explicit GraphQL review decision for this pull request.
    #[pyo3(signature = (decision=None))]
    fn set_review_decision(&self, decision: Option<String>) -> PyResult<()> {
        self.inner
            .set_review_decision(decision)
            .map_err(|error| PyRuntimeError::new_err(error.to_string()))
    }

    /// Records a timeline event and applies it to the pull request.
    fn add_timeline_event(&self, py: Python<'_>, seed: &Bound<'_, PyAny>) -> PyResult<()> {
        let seed = extract_seed::<fixtures::TimelineEventSeed>(py, seed)?;
        self.inner
            .add_timeline_event(seed)
            .map_err(|error| PyValueError::new_err(error.to_string()))
    }

    /// Moves the head branch to a commit, recording a force-push when history was rewritten.
    #[pyo3(signature = (sha, pushed_at=None, actor=None))]
    fn push_head(
        &self,
        py: Python<'_>,
        sha: &str,
        pushed_at: Option<&str>,
        actor: Option<&Bound<'_, PyAny>>,
    ) -> PyResult<()> {
        let actor = actor
            .map(|seed| extract_seed::<fixtures::UserSeed>(py, seed))
            .transpose()?;
        self.inner
            .push_head(sha, pushed_at, actor)
            .map_err(|error| PyValueError::new_err(error.to_string()))
    }
}

#[pymethods]
impl Review {
    /// Numeric review id.
    #[getter]
    fn id(&self) -> PyResult<i64> {
        self.inner
            .id()
            .map_err(|error| PyRuntimeError::new_err(error.to_string()))
    }

    /// GitHub global node id for this review.
    #[getter]
    fn node_id(&self) -> PyResult<String> {
        self.inner
            .node_id()
            .map_err(|error| PyRuntimeError::new_err(error.to_string()))
    }
}

#[pymethods]
impl WorkflowRun {
    /// Workflow run id.
    #[getter]
    fn id(&self) -> u64 {
        self.inner.id()
    }

    /// Sets the plain-text log served for a job in this run.
    fn set_job_log(&self, job_id: u64, text: String) -> PyResult<()> {
        self.inner
            .set_job_log(job_id, text)
            .map_err(|error| PyRuntimeError::new_err(error.to_string()))
    }
}

#[pymethods]
impl ActionsSecret {
    /// Secret name.
    #[getter]
    fn name(&self) -> &str {
        self.inner.name()
    }

    /// Encrypted value retained for fixture assertions.
    #[getter]
    fn encrypted_value(&self) -> PyResult<String> {
        self.inner
            .encrypted_value()
            .map_err(|error| PyRuntimeError::new_err(error.to_string()))
    }

    /// Public-key identifier used for encryption.
    #[getter]
    fn key_id(&self) -> PyResult<String> {
        self.inner
            .key_id()
            .map_err(|error| PyRuntimeError::new_err(error.to_string()))
    }
}

#[pymethods]
impl Commit {
    /// Commit SHA.
    #[getter]
    fn sha(&self) -> &str {
        self.inner.sha()
    }

    /// Adds a check run associated with this commit.
    fn add_check_run(&self, py: Python<'_>, seed: &Bound<'_, PyAny>) -> PyResult<()> {
        let seed = extract_seed::<fixtures::CheckRunSeed>(py, seed)?;
        self.inner
            .add_check_run(seed)
            .map_err(|error| PyValueError::new_err(error.to_string()))
    }

    /// Adds a commit status associated with this commit.
    fn add_status(&self, py: Python<'_>, seed: &Bound<'_, PyAny>) -> PyResult<()> {
        let seed = extract_seed::<fixtures::CommitStatusSeed>(py, seed)?;
        self.inner
            .add_status(seed)
            .map_err(|error| PyValueError::new_err(error.to_string()))
    }
}

#[pymethods]
impl Project {
    /// Projects v2 GraphQL node id.
    #[getter]
    fn node_id(&self) -> &str {
        self.inner.node_id()
    }

    /// Adds a single-select field with its available option names.
    fn add_field(&self, name: &str, options: Vec<String>) -> PyResult<()> {
        self.inner
            .add_field(name, options)
            .map_err(|error| PyRuntimeError::new_err(error.to_string()))
    }

    /// Adds an issue-backed item, with field names mapped to selected option names.
    fn add_issue_item(
        &self,
        issue: &Issue,
        field_values: BTreeMap<String, String>,
    ) -> PyResult<String> {
        self.inner
            .add_issue_item(&issue.inner, field_values)
            .map_err(|error| PyRuntimeError::new_err(error.to_string()))
    }
}

#[pymethods]
impl User {
    /// User login.
    #[getter]
    fn login(&self) -> &str {
        self.inner.login()
    }

    /// Issues a token acting as this user.
    fn add_token(&self, scopes: Vec<String>) -> PyResult<String> {
        let scope_refs = scopes.iter().map(String::as_str).collect::<Vec<_>>();
        Ok(self.inner.add_token(&scope_refs))
    }

    /// Issues a GitHub App user access token of app `app_id`, acting as this user.
    fn add_app_token(&self, app_id: u64) -> String {
        self.inner.add_app_token(app_id)
    }

    /// Sets the display name returned by public user endpoints.
    #[pyo3(signature = (name=None))]
    fn set_name(&self, name: Option<String>) {
        self.inner.set_name(name);
    }
}

#[pymethods]
impl Org {
    /// Organization login.
    #[getter]
    fn login(&self) -> &str {
        self.inner.login()
    }

    /// Sets the billing plan (`free`, `pro`, `team` or `enterprise`), or clears it with `None`.
    /// A plan limits rulesets and reviewers on the organization's private repositories.
    #[pyo3(signature = (plan))]
    fn set_plan(&self, plan: Option<&str>) -> PyResult<()> {
        let plan = plan
            .map(|name| {
                ninot_github::state::Plan::parse(name)
                    .ok_or_else(|| PyValueError::new_err(format!("unknown plan {name:?}")))
            })
            .transpose()?;
        self.inner
            .set_plan(plan)
            .map_err(|error| PyValueError::new_err(error.to_string()))
    }

    /// Adds members to the team slug of this organization, creating both if needed.
    fn add_team(&self, slug: &str, members: Vec<String>) -> PyResult<Team> {
        let member_refs = members.iter().map(String::as_str).collect::<Vec<_>>();
        let inner = self
            .inner
            .add_team(slug, &member_refs)
            .map_err(|error| PyValueError::new_err(error.to_string()))?;
        Ok(Team { inner })
    }

    /// Registers a self-hosted runner as the Actions runner would, using a one-time registration
    /// token from POST /orgs/{org}/actions/runners/registration-token.
    fn register_runner(
        &self,
        registration_token: &str,
        name: &str,
        labels: Vec<String>,
        os: &str,
    ) -> PyResult<Runner> {
        let label_refs = labels.iter().map(String::as_str).collect::<Vec<_>>();
        let inner = self
            .inner
            .register_runner(registration_token, name, &label_refs, os)
            .map_err(|error| PyValueError::new_err(error.to_string()))?;
        Ok(Runner { inner })
    }

    /// Returns a handle for a runner registered in this organization, or `None` when it is absent.
    fn runner(&self, runner_id: u64) -> Option<Runner> {
        self.inner.runner(runner_id).map(|inner| Runner { inner })
    }
}

#[pymethods]
impl Team {
    /// Team slug.
    #[getter]
    fn slug(&self) -> &str {
        self.inner.slug()
    }

    /// Owning organization.
    fn org(&self) -> PyResult<Org> {
        Ok(Org {
            inner: self.inner.org().clone(),
        })
    }
}

#[pymethods]
impl Runner {
    /// Runner id.
    #[getter]
    fn id(&self) -> u64 {
        self.inner.id()
    }

    /// Marks a runner offline, as if it had disconnected.
    fn set_offline(&self) -> PyResult<()> {
        self.inner
            .set_offline()
            .map_err(|error| PyValueError::new_err(error.to_string()))
    }
}

/// Operation ids of the REST operations this fake implements, in registry order.
#[pyfunction]
fn implemented_operations() -> Vec<&'static str> {
    ninot_github::IMPLEMENTED
        .iter()
        .map(|info| info.id)
        .collect()
}

/// Python module for Ninot GitHub.
#[pymodule]
fn _native(module: &Bound<PyModule>) -> PyResult<()> {
    module.add_function(wrap_pyfunction!(implemented_operations, module)?)?;
    module.add_class::<Server>()?;
    module.add_class::<User>()?;
    module.add_class::<Org>()?;
    module.add_class::<Team>()?;
    module.add_class::<Runner>()?;
    module.add_class::<Repository>()?;
    module.add_class::<Issue>()?;
    module.add_class::<PullRequest>()?;
    module.add_class::<Review>()?;
    module.add_class::<WorkflowRun>()?;
    module.add_class::<ActionsSecret>()?;
    module.add_class::<Commit>()?;
    module.add_class::<Project>()?;
    Ok(())
}

/// Converts a Python TypedDict into its concrete Rust seed model.
fn extract_seed<T: DeserializeOwned>(py: Python<'_>, value: &Bound<'_, PyAny>) -> PyResult<T> {
    let encoded = pyo3::types::PyModule::import_bound(py, "json")?
        .call_method1("dumps", (value,))?
        .extract::<String>()?;
    serde_json::from_str(&encoded)
        .map_err(|error| PyValueError::new_err(format!("invalid typed fixture seed: {error}")))
}

fn as_python_value<'py>(py: Python<'py>, value: &serde_json::Value) -> PyResult<Bound<'py, PyAny>> {
    let body = serde_json::to_string(value)
        .map_err(|error| PyRuntimeError::new_err(format!("cannot serialize profile: {error}")))?;
    pyo3::types::PyModule::import_bound(py, "json")?.call_method1("loads", (body,))
}
