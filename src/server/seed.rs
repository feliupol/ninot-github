//! The `Server` seeding API and the fixture handles it returns.

use super::*;

#[path = "seed_actions.rs"]
mod seed_actions;

/// A repository fixture handle. Repository-owned API state is seeded through this value.
#[derive(Clone)]
pub struct Repository {
    pub(super) app: Arc<App>,
    pub(super) owner: String,
    pub(super) name: String,
    pub(super) server_url: String,
}

/// An issue fixture handle, retaining its owning repository.
#[derive(Clone)]
pub struct Issue {
    repository: Repository,
    number: u64,
}

/// A pull-request fixture handle, retaining its owning repository.
#[derive(Clone)]
pub struct PullRequest {
    repository: Repository,
    number: u64,
}

/// A pull-request review owned by its pull request.
#[derive(Clone)]
pub struct Review {
    pull_request: PullRequest,
    id: i64,
}

/// An Actions workflow-run fixture handle.
#[derive(Clone)]
pub struct WorkflowRun {
    repository: Repository,
    id: u64,
}

/// An Actions workflow-job fixture handle.
#[derive(Clone)]
pub struct WorkflowJob {
    run_id: u64,
    id: u64,
}

/// An encrypted Actions secret fixture owned by a repository.
#[derive(Clone)]
pub struct ActionsSecret {
    repository: Repository,
    name: String,
}

/// A commit fixture handle, used to seed associated checks and statuses.
#[derive(Clone)]
pub struct Commit {
    repository: Repository,
    sha: String,
}

/// A Projects v2 board fixture handle.
#[derive(Clone)]
pub struct Project {
    app: Arc<App>,
    node_id: String,
}

/// A user fixture handle. User-owned API state is seeded through this value.
#[derive(Clone)]
pub struct User {
    pub(super) app: Arc<App>,
    pub(super) login: String,
}

/// An organization fixture handle. Organization-owned API state is seeded through this value.
#[derive(Clone)]
pub struct Org {
    app: Arc<App>,
    login: String,
}

/// A team fixture handle, retaining its owning organization.
#[derive(Clone)]
pub struct Team {
    org: Org,
    slug: String,
}

/// A self-hosted Actions runner fixture handle.
#[derive(Clone)]
pub struct Runner {
    org: Org,
    id: u64,
}

impl Server {
    /// Adds a user and returns a handle for seeding its fixture state.
    pub fn add_user(&self, login: &str) -> User {
        lock(&self.app.state).add_user(login);
        User {
            app: self.app.clone(),
            login: login.to_owned(),
        }
    }

    /// Returns a handle for an existing user, or `None` when it is absent.
    pub fn user(&self, login: &str) -> Option<User> {
        let state = lock(&self.app.state);
        if state.account(login).is_some() {
            Some(User {
                app: self.app.clone(),
                login: login.to_owned(),
            })
        } else {
            None
        }
    }

    /// Registers the OAuth credentials of GitHub App `app_id`, which the web flow checks.
    pub fn add_oauth_app(&self, client_id: &str, client_secret: &str, app_id: u64) {
        lock(&self.app.state).add_oauth_app(client_id, client_secret, app_id);
    }

    /// Adds an organization whose members administer its repositories, and returns a handle.
    pub fn add_org(&self, login: &str, members: &[&str]) -> Org {
        lock(&self.app.state).add_org(login, members);
        Org {
            app: self.app.clone(),
            login: login.to_owned(),
        }
    }

    /// Returns a handle for an existing organization, or `None` when it is absent.
    pub fn org(&self, login: &str) -> Option<Org> {
        let state = lock(&self.app.state);
        if state
            .account(login)
            .is_some_and(|account| account.kind == crate::state::AccountKind::Organization)
        {
            Some(Org {
                app: self.app.clone(),
                login: login.to_owned(),
            })
        } else {
            None
        }
    }

    /// Creates a repository and returns the handle that owns its fixture operations.
    pub fn add_repository(
        &self,
        owner: &str,
        name: &str,
        private: bool,
        description: Option<String>,
        language: Option<String>,
        default_branch: &str,
    ) -> io::Result<Repository> {
        self.app.add_repository(
            self.url(),
            owner,
            name,
            private,
            description,
            language,
            default_branch,
        )
    }

    /// Returns a handle for an existing repository.
    pub fn repository(&self, owner: &str, name: &str) -> Option<Repository> {
        let (owner, name) = {
            let state = lock(&self.app.state);
            let account = state.account(owner)?;
            let repository = account.repo(name)?;
            (account.login.clone(), repository.name.clone())
        };
        Some(Repository {
            app: self.app.clone(),
            owner,
            name,
            server_url: self.url().to_owned(),
        })
    }
}

impl App {
    /// Creates a repository and returns the handle that owns its fixture operations.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn add_repository(
        self: &Arc<Self>,
        server_url: &str,
        owner: &str,
        name: &str,
        private: bool,
        description: Option<String>,
        language: Option<String>,
        default_branch: &str,
    ) -> io::Result<Repository> {
        let storage = {
            let mut state = lock(&self.state);
            let repo = state
                .create_repo(owner, name, private, description.clone())
                .map_err(|response| {
                    io::Error::other(format!("cannot add repository: {}", response.status))
                })?;
            repo.git_dir
                .clone()
                .map(|directory| (directory, repo.default_branch.clone()))
        };
        if let Some((directory, branch)) = storage {
            handlers::repos::init_storage(&self.state, owner, name, &directory, &branch, false)?;
        }
        lock(&self.state).set_repo_metadata(owner, name, description, language, default_branch)?;
        Ok(Repository {
            app: self.clone(),
            owner: owner.to_owned(),
            name: name.to_owned(),
            server_url: server_url.to_owned(),
        })
    }
}

impl User {
    /// User login.
    pub fn login(&self) -> &str {
        &self.login
    }

    /// Issues a token acting as this user.
    pub fn add_token(&self, scopes: &[&str]) -> String {
        lock(&self.app.state).add_token(&self.login, scopes)
    }

    /// Issues a GitHub App user access token of app `app_id`, acting as this user.
    pub fn add_app_token(&self, app_id: u64) -> String {
        lock(&self.app.state).add_user_to_server_token(&self.login, app_id)
    }

    /// Sets the display name returned by public user endpoints.
    pub fn set_name(&self, name: Option<String>) {
        lock(&self.app.state).set_account_name(&self.login, name);
    }
}

impl Org {
    /// Organization login.
    pub fn login(&self) -> &str {
        &self.login
    }

    /// Adds `members` to the team `slug` of this organization, creating both if needed.
    ///
    /// # Errors
    /// When the organization key conflicts with a user login.
    pub fn add_team(&self, slug: &str, members: &[&str]) -> io::Result<Team> {
        let mut state = lock(&self.app.state);
        if state
            .account(&self.login)
            .is_some_and(|account| account.kind != crate::state::AccountKind::Organization)
        {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                format!("{} is a user, not an organization", self.login),
            ));
        }
        state.add_team(&self.login, slug, members);
        Ok(Team {
            org: self.clone(),
            slug: slug.to_owned(),
        })
    }

    /// Registers a self-hosted runner as the Actions runner would, using a one-time registration
    /// token from `POST /orgs/{org}/actions/runners/registration-token`.
    ///
    /// The runner comes online in the organization's default group. Reusing `registration_token`
    /// fails, and a failed attempt leaves the token unused.
    pub fn register_runner(
        &self,
        registration_token: &str,
        name: &str,
        labels: &[&str],
        os: &str,
    ) -> Result<Runner, &'static str> {
        let id = lock(&self.app.state).register_runner(
            &self.login,
            registration_token,
            name,
            labels,
            os,
        )?;
        Ok(Runner {
            org: self.clone(),
            id,
        })
    }

    /// Returns a handle for a runner registered in this organization, or `None` when it is absent.
    pub fn runner(&self, id: u64) -> Option<Runner> {
        lock(&self.app.state)
            .account(&self.login)
            .is_some_and(|account| account.runners.contains_key(&id))
            .then(|| Runner {
                org: self.clone(),
                id,
            })
    }
}

impl Team {
    /// Team slug.
    pub fn slug(&self) -> &str {
        &self.slug
    }

    /// Owning organization.
    pub fn org(&self) -> &Org {
        &self.org
    }
}

impl Runner {
    /// Runner id.
    pub fn id(&self) -> u64 {
        self.id
    }

    /// Marks a runner offline, as if it had disconnected.
    pub fn set_offline(&self) -> Result<(), &'static str> {
        lock(&self.org.app.state).set_runner_offline(&self.org.login, self.id)
    }
}

impl Repository {
    fn ensure_running(&self) -> io::Result<()> {
        ensure_app_running(&self.app)
    }

    /// Repository owner login.
    pub fn owner(&self) -> &str {
        &self.owner
    }

    /// Repository name.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// Returns a handle for an existing pull request in this repository.
    pub fn pull_request(&self, number: u64) -> io::Result<Option<PullRequest>> {
        self.ensure_running()?;
        let state = lock(&self.app.state);
        let pull = state
            .account(&self.owner)
            .and_then(|account| account.repo(&self.name))
            .and_then(|repository| repository.pull_requests.get(&number));
        if pull.is_none() {
            return Ok(None);
        }
        Ok(Some(PullRequest {
            repository: self.clone(),
            number,
        }))
    }

    /// Returns a handle for an existing issue in this repository.
    pub fn issue(&self, number: u64) -> io::Result<Option<Issue>> {
        self.ensure_running()?;
        let state = lock(&self.app.state);
        let Some(repository) = state
            .account(&self.owner)
            .and_then(|account| account.repo(&self.name))
        else {
            return Ok(None);
        };
        Ok(repository.issues.contains_key(&number).then(|| Issue {
            repository: self.clone(),
            number,
        }))
    }

    fn api_request(&self) -> ApiRequest {
        ApiRequest::for_urls(&self.server_url, None)
    }

    /// Locations of this repository, under the base URL fixtures render with.
    fn urls(&self) -> crate::urls::RepoUrls {
        crate::urls::Urls::new(&self.server_url, &self.server_url).repo(&self.owner, &self.name)
    }

    /// Returns the fixture handle for a commit SHA in this repository.
    pub fn commit(&self, sha: &str) -> io::Result<Commit> {
        self.ensure_running()?;
        Ok(Commit {
            repository: self.clone(),
            sha: sha.to_owned(),
        })
    }

    /// Sets whether GraphQL reports auto-merge as available for this repository.
    pub fn set_auto_merge_allowed(&self, allowed: bool) -> io::Result<()> {
        self.ensure_running()?;
        let mut state = lock(&self.app.state);
        require_repository(&state, &self.owner, &self.name)?;
        state.set_auto_merge_allowed(&self.owner, &self.name, allowed);
        Ok(())
    }

    /// Commits fixture bytes to a real Git branch and returns its commit handle.
    pub fn commit_file(
        &self,
        branch: &str,
        path: &std::path::Path,
        content: &[u8],
        message: &str,
    ) -> io::Result<Commit> {
        self.commit_file_by(branch, path, content, message, None, None)
    }

    /// Commits fixture bytes to a real Git branch as `author` and `committer`, and returns its
    /// commit handle. A missing committer is the author; a missing author is the fake itself,
    /// dated 2000-01-01.
    ///
    /// Open pull requests whose head is `branch` move to the new commit, which reaches the
    /// branch at its committer date, or now when no identity is given.
    pub fn commit_file_by(
        &self,
        branch: &str,
        path: &std::path::Path,
        content: &[u8],
        message: &str,
        author: Option<&crate::fixtures::GitIdentitySeed>,
        committer: Option<&crate::fixtures::GitIdentitySeed>,
    ) -> io::Result<Commit> {
        self.ensure_running()?;
        let committer = committer.or(author);
        for identity in [author, committer].into_iter().flatten() {
            crate::fixtures::parse_timestamp(&identity.date, "commit date")?;
        }
        let request = self.api_request();
        let mut state = lock(&self.app.state);
        let (sha, owner, branch_created) = {
            let account = state
                .account(&self.owner)
                .ok_or_else(|| not_found("repository does not exist"))?;
            let repo = account
                .repo(&self.name)
                .ok_or_else(|| not_found("repository does not exist"))?;
            let git_dir = repo
                .git_dir
                .as_ref()
                .ok_or_else(|| io::Error::other("repository has no Git storage"))?;
            let branch_existed =
                ninot_common::git::resolve_commit(git_dir, &format!("refs/heads/{branch}"))?
                    .is_some();
            let sha = match author {
                Some(author) => crate::fixture_git::commit(crate::fixture_git::Commit {
                    git_dir,
                    branch,
                    default_branch: &repo.default_branch,
                    path,
                    bytes: content,
                    message,
                    author: &git_identity(author),
                    committer: &git_identity(committer.unwrap_or(author)),
                })?,
                None => crate::fixture_git::commit_file(
                    git_dir,
                    branch,
                    &repo.default_branch,
                    path,
                    content,
                    message,
                )?,
            };
            (
                sha,
                crate::render::simple_user(&request, account),
                !branch_existed,
            )
        };
        let reached = match committer {
            Some(committer) => crate::fixtures::parse_timestamp(&committer.date, "commit date")?,
            None => crate::time::now_utc(),
        };
        let moved = crate::handlers::timeline::branch_moved(
            &mut state,
            &self.owner,
            &self.name,
            branch,
            &sha,
            reached,
            &owner,
        )?;
        let mut ctx =
            crate::webhooks::events::Ctx::new(&mut state, &request, &self.owner, &self.name);
        for item in &moved {
            crate::webhooks::events::pull_request::synchronize(
                &mut ctx,
                &item.pull,
                &item.before,
                &item.after,
                &owner,
            )
            .map_err(io::Error::other)?;
        }
        if branch_created {
            crate::webhooks::events::create::reference(&mut ctx, branch, "branch")
                .map_err(io::Error::other)?;
        }
        Ok(Commit {
            repository: self.clone(),
            sha,
        })
    }

    /// Copies an upstream repository's refs and objects into this repository as a fork.
    pub fn fork_from(&self, upstream: &Repository) -> io::Result<()> {
        self.ensure_running()?;
        upstream.ensure_running()?;
        if !Arc::ptr_eq(&self.app, &upstream.app) {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "fork source must belong to the same server",
            ));
        }
        let (target, source) = {
            let state = lock(&self.app.state);
            let target = state
                .account(&self.owner)
                .and_then(|account| account.repo(&self.name))
                .and_then(|repo| repo.git_dir.clone())
                .ok_or_else(|| io::Error::other("fork repository does not exist"))?;
            let source = state
                .account(&upstream.owner)
                .and_then(|account| account.repo(&upstream.name))
                .and_then(|repo| repo.git_dir.clone())
                .ok_or_else(|| io::Error::other("upstream repository does not exist"))?;
            (target, source)
        };
        crate::fixture_git::copy_refs(&target, &source)?;
        let mut state = lock(&self.app.state);
        let repo = state
            .account_mut(&self.owner)
            .and_then(|account| account.repo_mut(&self.name))
            .ok_or_else(|| io::Error::other("fork repository does not exist"))?;
        repo.fork_source = Some((upstream.owner.clone(), upstream.name.clone()));
        Ok(())
    }

    /// Seeds a GitHub App installation associated with this repository.
    pub fn add_installation(&self, installation_id: u64) -> io::Result<()> {
        self.add_installation_with_permissions(
            installation_id,
            None,
            crate::fixtures::InstallationPermissions::SEEDED,
        )
    }

    /// Seeds an installation and its explicit repository Actions secrets permission.
    pub fn add_installation_with_secrets_permission(
        &self,
        installation_id: u64,
        secrets_permission: Option<crate::fixtures::ActionsSecretsPermission>,
    ) -> io::Result<()> {
        self.add_installation_with_permissions(
            installation_id,
            None,
            seeded_with_secrets(secrets_permission),
        )
    }

    /// Seeds a GitHub App installation of `app_id` on this repository.
    pub fn add_app_installation(&self, installation_id: u64, app_id: u64) -> io::Result<()> {
        self.add_app_installation_with_secrets_permission(installation_id, app_id, None)
    }

    /// Seeds an installation of `app_id` on this repository with an explicit repository
    /// Actions secrets permission.
    pub fn add_app_installation_with_secrets_permission(
        &self,
        installation_id: u64,
        app_id: u64,
        secrets_permission: Option<crate::fixtures::ActionsSecretsPermission>,
    ) -> io::Result<()> {
        self.add_installation_with_permissions(
            installation_id,
            Some(app_id),
            seeded_with_secrets(secrets_permission),
        )
    }

    /// Seeds an installation of `app_id`, or of the default app 1, granting exactly
    /// `permissions` on this repository.
    pub fn add_installation_with_permissions(
        &self,
        installation_id: u64,
        app_id: Option<u64>,
        permissions: crate::fixtures::InstallationPermissions,
    ) -> io::Result<()> {
        self.ensure_running()?;
        permissions
            .validate()
            .map_err(|message| io::Error::new(io::ErrorKind::InvalidInput, message))?;
        lock(&self.app.state).insert_installation(
            &self.owner,
            &self.name,
            installation_id,
            app_id.unwrap_or(1),
            permissions,
        );
        Ok(())
    }

    /// Seeds a release, with its assets, and returns its id.
    pub fn add_release(&self, seed: crate::fixtures::ReleaseSeed) -> io::Result<u64> {
        use base64::Engine as _;
        use sha2::Digest as _;
        self.ensure_running()?;
        let invalid = |message: String| io::Error::new(io::ErrorKind::InvalidInput, message);
        if seed.tag_name.is_empty() {
            return Err(invalid("a release needs a tag_name".to_owned()));
        }
        let timestamp = |value: &Option<String>, kind: &str| {
            value
                .as_deref()
                .map(|value| {
                    crate::fixtures::parse_timestamp(value, kind)
                        .map(|parsed| crate::time::format(&parsed))
                })
                .transpose()
        };
        let created_at =
            timestamp(&seed.created_at, "release creation")?.unwrap_or_else(crate::time::now);
        let published_at = timestamp(&seed.published_at, "release publication")?
            .unwrap_or_else(|| created_at.clone());
        let author = seed
            .author
            .clone()
            .unwrap_or_else(|| ADMIN_LOGIN.to_owned());
        let mut state = lock(&self.app.state);
        if state.account(&author).is_none() {
            return Err(not_found("release author does not exist"));
        }
        let repo = state
            .account(&self.owner)
            .and_then(|account| account.repo(&self.name))
            .ok_or_else(|| not_found("repository does not exist"))?;
        if repo
            .releases
            .iter()
            .any(|release| release.tag_name == seed.tag_name)
        {
            return Err(invalid(format!("release {} already exists", seed.tag_name)));
        }
        let target = seed
            .target_commitish
            .clone()
            .unwrap_or_else(|| repo.default_branch.clone());
        if !seed.draft {
            handlers::releases::ensure_tag(repo, &seed.tag_name, &target).map_err(|response| {
                invalid(format!(
                    "cannot tag {}: status {}",
                    seed.tag_name, response.status
                ))
            })?;
        }
        let id = state.next_id();
        let mut assets = Vec::new();
        for asset in &seed.assets {
            let data = base64::engine::general_purpose::STANDARD
                .decode(&asset.content_base64)
                .map_err(|error| invalid(format!("asset {} is not base64: {error}", asset.name)))?;
            if assets
                .iter()
                .any(|existing: &crate::state::Asset| existing.name == asset.name)
            {
                return Err(invalid(format!("asset {} is listed twice", asset.name)));
            }
            assets.push(crate::state::Asset {
                id: state.next_id(),
                name: asset.name.clone(),
                label: asset.label.clone(),
                content_type: asset
                    .content_type
                    .clone()
                    .unwrap_or_else(|| "application/octet-stream".to_owned()),
                digest: format!("sha256:{:x}", sha2::Sha256::digest(&data)),
                data,
                uploader: author.clone(),
                created_at: created_at.clone(),
            });
        }
        state
            .account_mut(&self.owner)
            .and_then(|account| account.repo_mut(&self.name))
            .expect("repository was found above")
            .releases
            .push(crate::state::Release {
                id,
                tag_name: seed.tag_name,
                target_commitish: target,
                name: seed.name,
                body: seed.body,
                draft: seed.draft,
                prerelease: seed.prerelease,
                author,
                created_at,
                published_at: (!seed.draft).then_some(published_at),
                assets,
            });
        Ok(id)
    }

    /// Seeds the repository public key used to encrypt Actions secrets.
    pub fn set_actions_public_key(
        &self,
        seed: crate::fixtures::ActionsPublicKeySeed,
    ) -> io::Result<()> {
        self.ensure_running()?;
        let mut state = lock(&self.app.state);
        let repo = state
            .account_mut(&self.owner)
            .and_then(|account| account.repo_mut(&self.name))
            .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "repository does not exist"))?;
        repo.actions_public_key = Some(crate::state::ActionsPublicKey {
            key_id: seed.key_id,
            key: seed.key,
        });
        Ok(())
    }

    /// Seeds an already-encrypted Actions secret owned by this repository.
    pub fn add_actions_secret(
        &self,
        seed: crate::fixtures::ActionsSecretSeed,
    ) -> io::Result<ActionsSecret> {
        self.ensure_running()?;
        let mut state = lock(&self.app.state);
        let repo = state
            .account_mut(&self.owner)
            .and_then(|account| account.repo_mut(&self.name))
            .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "repository does not exist"))?;
        let public_key = repo.actions_public_key.as_ref().ok_or_else(|| {
            io::Error::new(io::ErrorKind::NotFound, "Actions public key does not exist")
        })?;
        if seed.key_id != public_key.key_id {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "Actions secret key id does not match the repository public key",
            ));
        }
        if repo.actions_secrets.contains_key(&seed.name) {
            return Err(io::Error::new(
                io::ErrorKind::AlreadyExists,
                "Actions secret already exists",
            ));
        }
        let name = seed.name;
        let now = crate::time::now_utc();
        repo.actions_secrets.insert(
            name.clone(),
            crate::state::StoredActionsSecret {
                name: name.clone(),
                encrypted_value: seed.encrypted_value,
                key_id: seed.key_id,
                created_at: now,
                updated_at: now,
            },
        );
        Ok(ActionsSecret {
            repository: self.clone(),
            name,
        })
    }

    /// Returns the repository-owned encrypted secret fixture, if present.
    pub fn actions_secret(&self, name: &str) -> io::Result<Option<ActionsSecret>> {
        self.ensure_running()?;
        let state = lock(&self.app.state);
        let repo = state
            .account(&self.owner)
            .and_then(|account| account.repo(&self.name))
            .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "repository does not exist"))?;
        Ok(repo
            .actions_secrets
            .contains_key(name)
            .then(|| ActionsSecret {
                repository: self.clone(),
                name: name.to_owned(),
            }))
    }

    /// Creates an issue with a sparse typed REST seed.
    pub fn add_issue(&self, number: u64, seed: crate::fixtures::IssueSeed) -> io::Result<Issue> {
        self.ensure_running()?;
        let request = self.api_request();
        let mut state = lock(&self.app.state);
        let default_author = {
            let account = state.account(&self.owner).ok_or_else(|| {
                io::Error::new(io::ErrorKind::NotFound, "repository owner does not exist")
            })?;
            account.repo(&self.name).ok_or_else(|| {
                io::Error::new(io::ErrorKind::NotFound, "repository does not exist")
            })?;
            crate::state::Name::new(account.login.clone())
        };
        let issue = crate::fixtures::seeded_issue(
            &mut state,
            &request,
            &self.owner,
            &self.name,
            default_author,
            number,
            seed,
        )?;
        state.add_issue(&self.owner, &self.name, issue);
        let issue = rendered_issue(&state, &request, self, number);
        let labels = crate::webhooks::events::issues::issue_labels(&issue);
        let mut ctx =
            crate::webhooks::events::Ctx::new(&mut state, &request, &self.owner, &self.name);
        crate::webhooks::events::issues::opened(&mut ctx, &issue).map_err(io::Error::other)?;
        for label in &labels {
            crate::webhooks::events::issues::labeled(&mut ctx, &issue, label)
                .map_err(io::Error::other)?;
        }
        Ok(Issue {
            repository: self.clone(),
            number,
        })
    }

    /// Creates a pull request with a sparse typed REST seed.
    pub fn add_pull_request(
        &self,
        number: u64,
        seed: crate::fixtures::PullRequestSeed,
    ) -> io::Result<PullRequest> {
        self.ensure_running()?;
        let request = self.api_request();
        let mut state = lock(&self.app.state);
        let (default_user, default_repository) = {
            let account = state.account(&self.owner).ok_or_else(|| {
                io::Error::new(io::ErrorKind::NotFound, "repository owner does not exist")
            })?;
            let repository = account.repo(&self.name).ok_or_else(|| {
                io::Error::new(io::ErrorKind::NotFound, "repository does not exist")
            })?;
            (
                crate::render::simple_user(&request, account),
                crate::render::repository_for_pull(
                    &request,
                    account,
                    repository,
                    crate::state::Permission {
                        admin: true,
                        push: true,
                        pull: true,
                    },
                ),
            )
        };
        let pull = crate::fixtures::seeded_pull_request(
            &mut state,
            &request,
            (&self.owner, &self.name),
            default_user,
            default_repository,
            number,
            seed,
        )?;
        let exists = state
            .account(&self.owner)
            .and_then(|account| account.repo(&self.name))
            .and_then(|repo| repo.pull_requests.get(&number))
            .is_some_and(|pull| pull.data.is_some());
        if exists {
            return Err(io::Error::new(
                io::ErrorKind::AlreadyExists,
                format!("pull request #{number} already exists"),
            ));
        }
        let data = {
            let entry = state.add_pull_request(&self.owner, &self.name, number, pull.data);
            entry.seeded_files = pull.files;
            for event in pull.events {
                entry
                    .apply_event(event)
                    .map_err(|message| io::Error::new(io::ErrorKind::InvalidInput, message))?;
            }
            entry.data.clone()
        };
        if let Some(data) = data {
            let labels = crate::webhooks::events::pull_request::pull_labels(&data);
            let mut ctx =
                crate::webhooks::events::Ctx::new(&mut state, &request, &self.owner, &self.name);
            crate::webhooks::events::pull_request::opened(&mut ctx, &data)
                .map_err(io::Error::other)?;
            for label in &labels {
                crate::webhooks::events::pull_request::labeled(&mut ctx, &data, label)
                    .map_err(io::Error::other)?;
            }
        }
        Ok(PullRequest {
            repository: self.clone(),
            number,
        })
    }

    /// Queues a job of a new workflow run for a self-hosted runner carrying every one of
    /// `labels`. Each of `scripts` is a `run:` step. A runner registered to the repository's
    /// organization takes the job through the Actions service endpoints, runs the steps, and
    /// reports the outcome; until then the job is `queued`.
    pub fn queue_script_job(&self, labels: &[&str], scripts: &[&str]) -> io::Result<WorkflowJob> {
        self.ensure_running()?;
        let request = self.api_request();
        let labels: Vec<String> = labels.iter().map(|label| (*label).to_owned()).collect();
        let scripts: Vec<String> = scripts.iter().map(|script| (*script).to_owned()).collect();
        let mut state = lock(&self.app.state);
        let (run_id, id) = state.queue_script_job(&self.owner, &self.name, &labels, &scripts)?;
        let (run, jobs) = {
            let repo = state
                .account(&self.owner)
                .and_then(|account| account.repo(&self.name))
                .ok_or_else(|| not_found("repository does not exist"))?;
            let account = state.account(&self.owner).expect("repository owner exists");
            let run = repo.workflow_runs.iter().find(|run| run.id == run_id);
            let jobs = run
                .map(|run| {
                    repo.workflow_jobs
                        .get(&run_id)
                        .into_iter()
                        .flatten()
                        .map(|job| {
                            crate::render::workflow_job(&request, &self.owner, &self.name, run, job)
                        })
                        .collect::<Vec<_>>()
                })
                .unwrap_or_default();
            let run = run.map(|run| crate::render::workflow_run(&request, account, repo, run));
            (run, jobs)
        };
        if let Some(run) = run {
            let mut ctx =
                crate::webhooks::events::Ctx::new(&mut state, &request, &self.owner, &self.name);
            crate::webhooks::events::workflow_run::deliver(&mut ctx, &run)
                .map_err(io::Error::other)?;
            for job in &jobs {
                crate::webhooks::events::workflow_job::deliver(&mut ctx, &run, job)
                    .map_err(io::Error::other)?;
            }
        }
        Ok(WorkflowJob { run_id, id })
    }

    /// Creates a workflow run and its jobs with sparse typed seeds.
    pub fn add_workflow_run(
        &self,
        seed: crate::fixtures::WorkflowRunSeed,
        jobs: Vec<crate::fixtures::JobSeed>,
    ) -> io::Result<WorkflowRun> {
        self.ensure_running()?;
        let request = self.api_request();
        let mut state = lock(&self.app.state);
        let run = crate::fixtures::seeded_workflow_run(seed)?;
        let run_id = run.id;
        let jobs = jobs
            .into_iter()
            .enumerate()
            .map(|(index, seed)| crate::fixtures::seeded_job(seed, index))
            .collect::<io::Result<Vec<_>>>()?;
        let (stored_run, stored_jobs) = {
            let account = state.account(&self.owner).ok_or_else(|| {
                io::Error::new(io::ErrorKind::NotFound, "repository owner does not exist")
            })?;
            let repository = account.repo(&self.name).ok_or_else(|| {
                io::Error::new(io::ErrorKind::NotFound, "repository does not exist")
            })?;
            let jobs = jobs
                .iter()
                .map(|job| {
                    crate::render::workflow_job(&request, &self.owner, &self.name, &run, job)
                })
                .collect::<Vec<_>>();
            (
                crate::render::workflow_run(&request, account, repository, &run),
                jobs,
            )
        };
        state.add_workflow_run(&self.owner, &self.name, run, jobs);
        let mut ctx =
            crate::webhooks::events::Ctx::new(&mut state, &request, &self.owner, &self.name);
        crate::webhooks::events::workflow_run::deliver(&mut ctx, &stored_run)
            .map_err(io::Error::other)?;
        for job in &stored_jobs {
            crate::webhooks::events::workflow_job::deliver(&mut ctx, &stored_run, job)
                .map_err(io::Error::other)?;
        }
        Ok(WorkflowRun {
            repository: self.clone(),
            id: run_id,
        })
    }

    /// Creates a Projects v2 board owned by this repository.
    pub fn add_project(&self, title: &str) -> io::Result<Project> {
        self.ensure_running()?;
        let mut state = lock(&self.app.state);
        require_repository(&state, &self.owner, &self.name)?;
        let id = state.add_project(&self.owner, &self.name, title).id;
        Ok(Project {
            app: self.app.clone(),
            node_id: crate::render::node_id("ProjectV2", id),
        })
    }
}

impl ActionsSecret {
    /// The secret's name.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// Ciphertext stored by the fixture; it is not returned by GitHub REST GET/list routes.
    pub fn encrypted_value(&self) -> io::Result<String> {
        self.field(|secret| secret.encrypted_value.clone())
    }

    /// Identifier of the public key used to encrypt this secret.
    pub fn key_id(&self) -> io::Result<String> {
        self.field(|secret| secret.key_id.clone())
    }

    fn field<T>(
        &self,
        project: impl FnOnce(&crate::state::StoredActionsSecret) -> T,
    ) -> io::Result<T> {
        self.repository.ensure_running()?;
        let state = lock(&self.repository.app.state);
        state
            .account(&self.repository.owner)
            .and_then(|account| account.repo(&self.repository.name))
            .and_then(|repo| repo.actions_secrets.get(&self.name))
            .map(project)
            .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "Actions secret does not exist"))
    }
}

impl PullRequest {
    /// Pull request number.
    pub fn number(&self) -> u64 {
        self.number
    }

    /// Adds a review to this pull request.
    pub fn add_review(&self, seed: crate::fixtures::ReviewSeed) -> io::Result<Review> {
        self.repository.ensure_running()?;
        let urls = self.repository.urls().pull(self.number);
        let mut state = lock(&self.repository.app.state);
        require_pull_request(&state, &self.repository, self.number)?;
        let user = seeded_nullable_user(&mut state, &self.repository, seed.user)?;
        let default_id = {
            let pull = state
                .account(&self.repository.owner)
                .and_then(|account| account.repo(&self.repository.name))
                .and_then(|repo| repo.pull_requests.get(&self.number))
                .expect("pull request checked above");
            let mut candidate = self
                .number
                .checked_mul(100)
                .and_then(|id| id.checked_add(1))
                .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "review id overflow"))?;
            while pull
                .reviews
                .iter()
                .any(|review| i64::try_from(candidate).ok() == Some(review.id))
            {
                candidate = candidate.checked_add(1).ok_or_else(|| {
                    io::Error::new(io::ErrorKind::InvalidInput, "review id overflow")
                })?;
            }
            candidate
        };
        let id = match &seed.id {
            crate::fixtures::SeedField::Missing => i64::try_from(default_id)
                .map_err(|error| io::Error::new(io::ErrorKind::InvalidInput, error))?,
            crate::fixtures::SeedField::Present(id) => {
                crate::fixtures::model_id_signed(*id, "pull request review")?
            }
        };
        let global_id = u64::try_from(id)
            .map_err(|error| io::Error::new(io::ErrorKind::InvalidInput, error))?;
        let created = crate::state::now();
        let mut review = types::PullRequestReview {
            copilot_code_review_effort: None,
            is_copilot_code_review: None,
            author_association: types::AuthorAssociation::None,
            body: String::new(),
            body_html: None,
            body_text: None,
            commit_id: None,
            html_url: urls.review_html(id),
            id,
            links: types::PullRequestReviewLinks {
                html: types::PullRequestReviewLinksHtml {
                    href: urls.review_html(id),
                },
                pull_request: types::PullRequestReviewLinksPullRequest {
                    href: urls.api.clone(),
                },
            },
            node_id: crate::render::node_id("PullRequestReview", global_id),
            pull_request_url: urls.api.clone(),
            state: "COMMENTED".to_owned(),
            submitted_at: Some(crate::fixtures::parse_timestamp(
                &created,
                "review submitted_at",
            )?),
            user,
        };
        if state
            .account(&self.repository.owner)
            .and_then(|account| account.repo(&self.repository.name))
            .and_then(|repo| repo.pull_requests.get(&self.number))
            .is_some_and(|pull| pull.reviews.iter().any(|existing| existing.id == review.id))
        {
            return Err(io::Error::new(
                io::ErrorKind::AlreadyExists,
                format!("review {} already exists", review.id),
            ));
        }
        seed.body.apply(&mut review.body);
        seed.state.apply(&mut review.state);
        seed.commit_id.apply(&mut review.commit_id);
        if let crate::fixtures::SeedField::Present(value) = seed.submitted_at {
            review.submitted_at = value
                .map(|value| crate::fixtures::parse_timestamp(&value, "review submitted_at"))
                .transpose()?;
        }
        let id = review.id;
        let stored = review.clone();
        state.add_review(
            &self.repository.owner,
            &self.repository.name,
            self.number,
            review,
        );
        let pull = state
            .account(&self.repository.owner)
            .and_then(|account| account.repo(&self.repository.name))
            .and_then(|repo| repo.pull_requests.get(&self.number))
            .and_then(|pull| pull.data.clone());
        if let Some(pull) = pull {
            let request = self.repository.api_request();
            let mut ctx = crate::webhooks::events::Ctx::new(
                &mut state,
                &request,
                &self.repository.owner,
                &self.repository.name,
            );
            crate::webhooks::events::pull_request_review::submitted(&mut ctx, &pull, &stored)
                .map_err(io::Error::other)?;
        }
        Ok(Review {
            pull_request: self.clone(),
            id,
        })
    }

    /// Adds an issue comment to this pull request.
    pub fn add_issue_comment(&self, seed: crate::fixtures::IssueCommentSeed) -> io::Result<()> {
        add_issue_comment(&self.repository, self.number, seed)
    }

    /// Adds a review comment to this pull request.
    pub fn add_review_comment(&self, seed: crate::fixtures::ReviewCommentSeed) -> io::Result<()> {
        add_review_comment(&self.repository, self.number, seed)
    }

    /// Adds a persisted GraphQL review thread and returns its node id.
    pub fn add_review_thread(&self, seed: crate::fixtures::ReviewThreadSeed) -> io::Result<String> {
        self.repository.ensure_running()?;
        let supplied_id = match &seed.id {
            crate::fixtures::SeedField::Present(id) => Some(id.clone()),
            crate::fixtures::SeedField::Missing => None,
        };
        let mut state = lock(&self.repository.app.state);
        require_pull_request(&state, &self.repository, self.number)?;
        let thread_index = state
            .account(&self.repository.owner)
            .and_then(|account| account.repo(&self.repository.name))
            .and_then(|repo| repo.pull_requests.get(&self.number))
            .map(|pull| pull.review_threads.len())
            .ok_or_else(|| not_found("pull request does not exist"))?;
        let thread = crate::state::ReviewThread {
            id: supplied_id.unwrap_or_else(|| {
                crate::render::node_id("PullRequestReviewThread", state.next_id())
            }),
            is_resolved: match seed.is_resolved {
                crate::fixtures::SeedField::Missing => false,
                crate::fixtures::SeedField::Present(value) => value,
            },
            path: match seed.path {
                crate::fixtures::SeedField::Missing => None,
                crate::fixtures::SeedField::Present(value) => value,
            },
            line: match seed.line {
                crate::fixtures::SeedField::Missing => None,
                crate::fixtures::SeedField::Present(value) => value,
            },
            comments: match seed.comments {
                crate::fixtures::SeedField::Missing => Vec::new(),
                crate::fixtures::SeedField::Present(comments) => comments
                    .into_iter()
                    .enumerate()
                    .map(|(index, comment)| -> io::Result<_> {
                        let id = thread_comment_id(self.number, thread_index, index)?;
                        Ok(crate::state::ReviewThreadComment {
                            id,
                            body: match comment.body {
                                crate::fixtures::SeedField::Missing => String::new(),
                                crate::fixtures::SeedField::Present(value) => value,
                            },
                            updated_at: match comment.updated_at {
                                crate::fixtures::SeedField::Missing => String::new(),
                                crate::fixtures::SeedField::Present(value) => value,
                            },
                        })
                    })
                    .collect::<io::Result<Vec<_>>>()?,
            },
        };
        let thread_id = thread.id.clone();
        state.add_review_thread(
            &self.repository.owner,
            &self.repository.name,
            self.number,
            thread,
        );
        Ok(thread_id)
    }

    /// Sets the explicit GraphQL review decision for this pull request: `APPROVED`,
    /// `CHANGES_REQUESTED` or `REVIEW_REQUIRED`.
    pub fn set_review_decision(&self, decision: Option<String>) -> io::Result<()> {
        let decision = decision
            .map(|text| {
                crate::state::ReviewDecision::parse(&text).ok_or_else(|| {
                    io::Error::new(
                        io::ErrorKind::InvalidInput,
                        format!("unknown review decision {text}"),
                    )
                })
            })
            .transpose()?;
        self.repository.ensure_running()?;
        let mut state = lock(&self.repository.app.state);
        require_pull_request(&state, &self.repository, self.number)?;
        state.set_review_decision(
            &self.repository.owner,
            &self.repository.name,
            self.number,
            decision,
        );
        Ok(())
    }

    /// Records a timeline event, applying it to the pull request as the action would: readying
    /// or drafting it, requesting or withdrawing a review, merging, closing or reopening it.
    ///
    /// # Errors
    ///
    /// Refuses an unknown event, a force-push (use [`Self::push_head`]), an event dated before
    /// the pull request's creation or its latest event, and one its current state does not
    /// allow, such as readying a pull request that is not a draft.
    pub fn add_timeline_event(&self, seed: crate::fixtures::TimelineEventSeed) -> io::Result<()> {
        use crate::fixtures::SeedField;
        use crate::state::TimelineEventKind;
        self.repository.ensure_running()?;
        let invalid = |message: String| io::Error::new(io::ErrorKind::InvalidInput, message);
        let kind = TimelineEventKind::parse(&seed.event)
            .filter(|kind| *kind != TimelineEventKind::HeadRefForcePushed)
            .ok_or_else(|| {
                invalid(format!(
                    "cannot seed timeline event '{}'; force-pushes come from push_head",
                    seed.event
                ))
            })?;
        let created_at = crate::fixtures::parse_timestamp(&seed.created_at, "event created_at")?;
        let request = self.repository.api_request();
        let mut state = lock(&self.repository.app.state);
        require_pull_request(&state, &self.repository, self.number)?;
        let (author, head_sha, earliest) = {
            let pull = state
                .account(&self.repository.owner)
                .and_then(|account| account.repo(&self.repository.name))
                .and_then(|repo| repo.pull_requests.get(&self.number))
                .expect("pull request checked above");
            let data = pull
                .data
                .as_ref()
                .ok_or_else(|| invalid("the pull request has no REST model".to_owned()))?;
            let latest = pull.events.iter().map(|event| event.created_at).max();
            (
                data.user.clone(),
                data.head.sha.clone(),
                latest.map_or(data.created_at, |latest| latest.max(data.created_at)),
            )
        };
        if created_at < earliest {
            return Err(invalid(format!(
                "event {} at {} is earlier than the pull request's creation or latest event ({})",
                seed.event,
                seed.created_at,
                crate::time::format(&earliest)
            )));
        }
        let actor = match seed.actor {
            SeedField::Present(user) => crate::fixtures::simple_user(&mut state, &request, user)?,
            SeedField::Missing => author,
        };
        let requested_reviewer = match seed.requested_reviewer {
            SeedField::Present(user) => {
                Some(crate::fixtures::simple_user(&mut state, &request, user)?)
            }
            SeedField::Missing => None,
        };
        let requested_team = match seed.requested_team {
            SeedField::Present(team) => Some(crate::fixtures::requested_team(
                &mut state,
                &request,
                &self.repository.owner,
                &team.slug,
            )?),
            SeedField::Missing => None,
        };
        let is_request = matches!(
            kind,
            TimelineEventKind::ReviewRequested | TimelineEventKind::ReviewRequestRemoved
        );
        if is_request != (requested_reviewer.is_some() || requested_team.is_some())
            || (requested_reviewer.is_some() && requested_team.is_some())
        {
            return Err(invalid(
                "review-request events name exactly one requested_reviewer or requested_team; \
                 other events name neither"
                    .to_owned(),
            ));
        }
        let commit_id = match (kind, seed.commit_id) {
            (TimelineEventKind::Merged, SeedField::Present(sha)) => Some(sha),
            (TimelineEventKind::Merged, SeedField::Missing) => Some(head_sha),
            (_, SeedField::Present(_)) => {
                return Err(invalid("only a merged event names a commit_id".to_owned()));
            }
            (_, SeedField::Missing) => None,
        };
        let id = state.next_id();
        let pull = state
            .account_mut(&self.repository.owner)
            .and_then(|account| account.repo_mut(&self.repository.name))
            .and_then(|repo| repo.pull_requests.get_mut(&self.number))
            .expect("pull request checked above");
        pull.apply_event(crate::state::NewTimelineEvent {
            id,
            kind,
            actor,
            created_at,
            commit_id,
            requested_reviewer,
            requested_team,
        })
        .map_err(invalid)
    }

    /// Moves the pull request's head branch to `sha`, a commit already in the repository, as a
    /// push at `pushed_at` (now by default) by `actor` (the author by default) would.
    ///
    /// Commits new to the branch are listed in the timeline at `pushed_at`. When the old head
    /// is not an ancestor of `sha`, a `head_ref_force_pushed` event is recorded.
    ///
    /// # Errors
    ///
    /// Fails for a closed pull request, a commit the repository does not have, a malformed
    /// timestamp, and git failures.
    pub fn push_head(
        &self,
        sha: &str,
        pushed_at: Option<&str>,
        actor: Option<crate::fixtures::UserSeed>,
    ) -> io::Result<()> {
        self.repository.ensure_running()?;
        let at = match pushed_at {
            Some(value) => crate::fixtures::parse_timestamp(value, "pushed_at")?,
            None => crate::time::now_utc(),
        };
        let request = self.repository.api_request();
        let mut state = lock(&self.repository.app.state);
        require_pull_request(&state, &self.repository, self.number)?;
        let (git_dir, branch, author, open, before_sha) = {
            let repo = state
                .account(&self.repository.owner)
                .and_then(|account| account.repo(&self.repository.name))
                .expect("pull request checked above");
            let data = repo
                .pull_requests
                .get(&self.number)
                .and_then(|pull| pull.data.as_ref())
                .ok_or_else(|| not_found("the pull request has no REST model"))?;
            (
                repo.git_dir
                    .clone()
                    .ok_or_else(|| io::Error::other("repository has no Git storage"))?,
                data.head.ref_.clone(),
                data.user.clone(),
                data.state == types::PullRequestState::Open,
                data.head.sha.clone(),
            )
        };
        if !open {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "a push does not move the head of a closed pull request",
            ));
        }
        let sha = ninot_common::git::resolve_commit(&git_dir, sha)?
            .ok_or_else(|| not_found(format!("commit {sha} is not in the repository")))?;
        let branch_existed =
            ninot_common::git::resolve_commit(&git_dir, &format!("refs/heads/{branch}"))?.is_some();
        let actor = match actor {
            Some(user) => crate::fixtures::simple_user(&mut state, &request, user)?,
            None => author,
        };
        let event_id = state.next_id();
        ninot_common::git::create_ref(
            &git_dir,
            &format!("refs/heads/{branch}"),
            &sha,
            &crate::handlers::BOT,
        )?;
        let after = {
            let pull = state
                .account_mut(&self.repository.owner)
                .and_then(|account| account.repo_mut(&self.repository.name))
                .and_then(|repo| repo.pull_requests.get_mut(&self.number))
                .expect("pull request checked above");
            crate::handlers::timeline::record_head_update(
                &git_dir,
                pull,
                &sha,
                at,
                actor.clone(),
                event_id,
            )?;
            pull.data.clone()
        };
        let mut ctx = crate::webhooks::events::Ctx::new(
            &mut state,
            &request,
            &self.repository.owner,
            &self.repository.name,
        );
        if let Some(data) = &after
            && data.head.sha != before_sha
        {
            crate::webhooks::events::pull_request::synchronize(
                &mut ctx,
                data,
                &before_sha,
                &data.head.sha,
                &actor,
            )
            .map_err(io::Error::other)?;
        }
        if !branch_existed {
            crate::webhooks::events::create::reference(&mut ctx, &branch, "branch")
                .map_err(io::Error::other)?;
        }
        Ok(())
    }
}

impl Review {
    /// Numeric review id.
    pub fn id(&self) -> io::Result<i64> {
        self.pull_request.repository.ensure_running()?;
        let state = lock(&self.pull_request.repository.app.state);
        state
            .account(&self.pull_request.repository.owner)
            .and_then(|account| account.repo(&self.pull_request.repository.name))
            .and_then(|repo| repo.pull_requests.get(&self.pull_request.number))
            .and_then(|pull| pull.reviews.iter().find(|review| review.id == self.id))
            .map(|review| review.id)
            .ok_or_else(|| {
                io::Error::new(
                    io::ErrorKind::NotFound,
                    "pull request review does not exist",
                )
            })
    }

    /// GitHub global node id for this review.
    pub fn node_id(&self) -> io::Result<String> {
        self.pull_request.repository.ensure_running()?;
        let state = lock(&self.pull_request.repository.app.state);
        state
            .account(&self.pull_request.repository.owner)
            .and_then(|account| account.repo(&self.pull_request.repository.name))
            .and_then(|repo| repo.pull_requests.get(&self.pull_request.number))
            .and_then(|pull| pull.reviews.iter().find(|review| review.id == self.id))
            .map(|review| review.node_id.clone())
            .ok_or_else(|| {
                io::Error::new(
                    io::ErrorKind::NotFound,
                    "pull request review does not exist",
                )
            })
    }
}

impl Issue {
    /// Issue number.
    pub fn number(&self) -> u64 {
        self.number
    }

    /// Adds a comment to this issue.
    pub fn add_comment(&self, seed: crate::fixtures::IssueCommentSeed) -> io::Result<()> {
        self.repository.ensure_running()?;
        add_issue_comment(&self.repository, self.number, seed)
    }
}

impl WorkflowJob {
    /// Workflow job identifier.
    pub fn id(&self) -> u64 {
        self.id
    }

    /// Identifier of the workflow run the job belongs to.
    pub fn run_id(&self) -> u64 {
        self.run_id
    }
}

impl WorkflowRun {
    /// Workflow run identifier.
    pub fn id(&self) -> u64 {
        self.id
    }

    /// Seeds a plain-text log for a job in this run.
    pub fn set_job_log(&self, job_id: u64, text: String) -> io::Result<()> {
        self.repository.ensure_running()?;
        let mut state = lock(&self.repository.app.state);
        require_repository(&state, &self.repository.owner, &self.repository.name)?;
        let repo = state
            .account_mut(&self.repository.owner)
            .and_then(|account| account.repo_mut(&self.repository.name))
            .ok_or_else(|| not_found("repository does not exist"))?;
        repo.workflow_job_logs.insert(job_id, text);
        Ok(())
    }
}

impl Commit {
    /// Commit SHA.
    pub fn sha(&self) -> &str {
        &self.sha
    }

    /// Adds a check run associated with this commit.
    pub fn add_check_run(&self, seed: crate::fixtures::CheckRunSeed) -> io::Result<()> {
        self.repository.ensure_running()?;
        let request = self.repository.api_request();
        let mut state = lock(&self.repository.app.state);
        require_repository(&state, &self.repository.owner, &self.repository.name)?;
        let fallback = state
            .account(&self.repository.owner)
            .and_then(|account| account.repo(&self.repository.name))
            .map_or(0, |repo| {
                crate::handlers::checks_model::commit_runs(repo, &self.sha).len()
            });
        let first = fallback == 0;
        let record =
            crate::fixtures::seeded_check_run(&mut state, &request, &self.sha, seed, fallback)?;
        let check = {
            let account = state.account(&self.repository.owner).ok_or_else(|| {
                io::Error::new(io::ErrorKind::NotFound, "repository owner does not exist")
            })?;
            crate::handlers::checks_model::render_run(
                &request,
                account,
                &self.repository.name,
                &record,
            )
        };
        state.add_check_run(&self.repository.owner, &self.repository.name, record);
        let mut ctx = crate::webhooks::events::Ctx::new(
            &mut state,
            &request,
            &self.repository.owner,
            &self.repository.name,
        );
        if first {
            crate::webhooks::events::check_suite::requested(&mut ctx, &check)
                .map_err(io::Error::other)?;
        }
        crate::webhooks::events::check_run::created(&mut ctx, &check).map_err(io::Error::other)?;
        Ok(())
    }

    /// Adds a commit status associated with this commit.
    pub fn add_status(&self, seed: crate::fixtures::CommitStatusSeed) -> io::Result<()> {
        self.repository.ensure_running()?;
        let request = self.repository.api_request();
        let mut state = lock(&self.repository.app.state);
        require_repository(&state, &self.repository.owner, &self.repository.name)?;
        let fallback = state
            .account(&self.repository.owner)
            .and_then(|account| account.repo(&self.repository.name))
            .and_then(|repo| repo.commit_statuses.get(&self.sha))
            .map_or(0, Vec::len);
        let status = {
            let account = state.account(&self.repository.owner).ok_or_else(|| {
                io::Error::new(io::ErrorKind::NotFound, "repository owner does not exist")
            })?;
            crate::fixtures::seeded_commit_status(&request, account, seed, fallback)?
        };
        let urls = request
            .urls()
            .repo(&self.repository.owner, &self.repository.name);
        let rendered = crate::handlers::status_model::status(&urls, &self.sha, &status);
        state.add_commit_status(
            &self.repository.owner,
            &self.repository.name,
            &self.sha,
            status,
        );
        let mut ctx = crate::webhooks::events::Ctx::new(
            &mut state,
            &request,
            &self.repository.owner,
            &self.repository.name,
        );
        crate::webhooks::events::status::commit_status(&mut ctx, &self.sha, &rendered)
            .map_err(io::Error::other)?;
        Ok(())
    }
}

impl Project {
    /// Projects v2 GraphQL node id.
    pub fn node_id(&self) -> &str {
        &self.node_id
    }

    /// Adds a single-select field and its options.
    pub fn add_field(&self, name: &str, options: Vec<String>) -> io::Result<()> {
        ensure_app_running(&self.app)?;
        let id =
            crate::graphql::database_id(&self.node_id).expect("project id is a GraphQL node id");
        lock(&self.app.state).add_project_field(id, name, options);
        Ok(())
    }

    /// Adds an issue-backed project item.
    pub fn add_issue_item(
        &self,
        issue: &Issue,
        field_values: std::collections::BTreeMap<String, String>,
    ) -> io::Result<String> {
        ensure_app_running(&self.app)?;
        issue.repository.ensure_running()?;
        if !Arc::ptr_eq(&self.app, &issue.repository.app) {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "project and issue must belong to the same server",
            ));
        }
        let state = lock(&self.app.state);
        require_issue(&state, &issue.repository, issue.number)?;
        drop(state);
        let id =
            crate::graphql::database_id(&self.node_id).expect("project id is a GraphQL node id");
        let item = lock(&self.app.state).add_project_item(
            id,
            &issue.repository.owner,
            &issue.repository.name,
            issue.number,
            field_values,
        );
        Ok(crate::render::node_id("ProjectV2Item", item))
    }
}

/// A seeded commit identity as git records it.
fn git_identity(seed: &crate::fixtures::GitIdentitySeed) -> crate::fixture_git::Identity<'_> {
    crate::fixture_git::Identity {
        name: &seed.name,
        email: &seed.email,
        date: &seed.date,
    }
}

fn seeded_nullable_user(
    state: &mut State,
    repository: &Repository,
    seed: crate::fixtures::SeedField<Option<crate::fixtures::UserSeed>>,
) -> io::Result<Option<types::NullableSimpleUser>> {
    match seed {
        crate::fixtures::SeedField::Present(None) => Ok(None),
        crate::fixtures::SeedField::Present(Some(seed)) => {
            let request = repository.api_request();
            crate::fixtures::simple_user(state, &request, seed).map(|user| Some(user.into()))
        }
        crate::fixtures::SeedField::Missing => {
            let request = repository.api_request();
            crate::fixtures::simple_user(state, &request, crate::fixtures::UserSeed::default())
                .map(|user| Some(user.into()))
        }
    }
}

fn require_repository(state: &State, owner: &str, name: &str) -> io::Result<()> {
    state
        .account(owner)
        .and_then(|account| account.repo(name))
        .map(|_| ())
        .ok_or_else(|| not_found(format!("repository {owner}/{name} does not exist")))
}

fn require_pull_request(state: &State, repository: &Repository, number: u64) -> io::Result<()> {
    state
        .account(&repository.owner)
        .and_then(|account| account.repo(&repository.name))
        .and_then(|repo| repo.pull_requests.get(&number))
        .map(|_| ())
        .ok_or_else(|| {
            not_found(format!(
                "pull request {}/{}#{number} does not exist",
                repository.owner, repository.name
            ))
        })
}

fn require_issue(state: &State, repository: &Repository, number: u64) -> io::Result<()> {
    state
        .account(&repository.owner)
        .and_then(|account| account.repo(&repository.name))
        .and_then(|repo| repo.issues.get(&number))
        .map(|_| ())
        .ok_or_else(|| {
            not_found(format!(
                "issue {}/{}#{number} does not exist",
                repository.owner, repository.name
            ))
        })
}

/// The stored issue `number` of `repository` as the REST API returns it.
fn rendered_issue(
    state: &State,
    request: &ApiRequest,
    repository: &Repository,
    number: u64,
) -> types::Issue {
    let account = state
        .account(&repository.owner)
        .expect("the repository owner exists");
    let repo = account
        .repo(&repository.name)
        .expect("the repository exists");
    let context = crate::render::IssueContext {
        state,
        request,
        owner: &account.login,
        repo,
    };
    crate::render::issue(context, &repo.issues[&number])
}

fn not_found(message: impl Into<String>) -> io::Error {
    io::Error::new(io::ErrorKind::NotFound, message.into())
}

fn add_issue_comment(
    repository: &Repository,
    number: u64,
    seed: crate::fixtures::IssueCommentSeed,
) -> io::Result<()> {
    repository.ensure_running()?;
    let repo_urls = repository.urls();
    let mut state = lock(&repository.app.state);
    require_repository(&state, &repository.owner, &repository.name)?;
    let repo = state
        .account(&repository.owner)
        .and_then(|account| account.repo(&repository.name))
        .ok_or_else(|| not_found("repository does not exist"))?;
    if !repo.issues.contains_key(&number) && !repo.pull_requests.contains_key(&number) {
        return Err(not_found(format!(
            "issue or pull request {}/{}#{number} does not exist",
            repository.owner, repository.name
        )));
    }
    if repo.issues.contains_key(&number) {
        return create_comment_on_issue(&mut state, repository, number, seed);
    }
    let user = seeded_nullable_user(&mut state, repository, seed.user)?;
    let global_id = state.next_id();
    let id = crate::render::id(global_id);
    let now = crate::state::now();
    let timestamp = crate::fixtures::parse_timestamp(&now, "issue comment created_at")?;
    let mut comment = types::IssueComment {
        author_association: Some(types::AuthorAssociation::None),
        body: Some(String::new()),
        body_html: None,
        body_text: None,
        created_at: timestamp,
        html_url: repo_urls.pull(number).comment_html(id),
        id,
        issue_url: repo_urls.issue(number).api,
        minimized: None,
        node_id: crate::render::node_id("IssueComment", global_id),
        performed_via_github_app: None,
        pin: None,
        reactions: None,
        updated_at: crate::fixtures::parse_timestamp(&now, "issue comment updated_at")?,
        url: repo_urls.issue_comment(id),
        user,
    };
    seed.body
        .apply(comment.body.get_or_insert_with(String::new));
    if let crate::fixtures::SeedField::Present(value) = seed.created_at {
        comment.created_at = crate::fixtures::parse_timestamp(&value, "issue comment created_at")?;
    }
    if let crate::fixtures::SeedField::Present(value) = seed.updated_at {
        comment.updated_at = crate::fixtures::parse_timestamp(&value, "issue comment updated_at")?;
    }
    state.add_issue_comment(&repository.owner, &repository.name, number, comment.clone());
    let request = repository.api_request();
    let mut ctx = crate::webhooks::events::Ctx::new(
        &mut state,
        &request,
        &repository.owner,
        &repository.name,
    );
    crate::webhooks::events::issue_comment::created(&mut ctx, number, &comment)
        .map_err(io::Error::other)?;
    Ok(())
}

/// Seeds a comment on the stored issue `number`. Its author is seeded by login alone.
fn create_comment_on_issue(
    state: &mut State,
    repository: &Repository,
    number: u64,
    seed: crate::fixtures::IssueCommentSeed,
) -> io::Result<()> {
    let author = match seed.user {
        crate::fixtures::SeedField::Present(None) => None,
        crate::fixtures::SeedField::Present(Some(user)) => Some(crate::fixtures::seeded_login(
            state,
            user,
            "issue comment author",
        )?),
        crate::fixtures::SeedField::Missing => Some(crate::fixtures::seeded_login(
            state,
            crate::fixtures::UserSeed::default(),
            "issue comment author",
        )?),
    };
    let id = state.next_id();
    let now = crate::time::now_utc();
    let mut comment = crate::state::Comment {
        id,
        author,
        body: String::new(),
        created_at: now,
        updated_at: now,
    };
    seed.body.apply(&mut comment.body);
    if let crate::fixtures::SeedField::Present(value) = seed.created_at {
        comment.created_at = crate::fixtures::parse_timestamp(&value, "issue comment created_at")?;
    }
    if let crate::fixtures::SeedField::Present(value) = seed.updated_at {
        comment.updated_at = crate::fixtures::parse_timestamp(&value, "issue comment updated_at")?;
    }
    state
        .account_mut(&repository.owner)
        .and_then(|account| account.repo_mut(&repository.name))
        .and_then(|repo| repo.issues.get_mut(&number))
        .expect("the issue exists")
        .comments
        .push(comment.clone());
    let request = repository.api_request();
    let rendered = {
        let account = state
            .account(&repository.owner)
            .expect("the repository owner exists");
        let repo = account
            .repo(&repository.name)
            .expect("the repository exists");
        let context = crate::render::IssueContext {
            state,
            request: &request,
            owner: &account.login,
            repo,
        };
        crate::render::issue_comment(context, number, &comment)
    };
    let mut ctx =
        crate::webhooks::events::Ctx::new(state, &request, &repository.owner, &repository.name);
    crate::webhooks::events::issue_comment::created(&mut ctx, number, &rendered)
        .map_err(io::Error::other)?;
    Ok(())
}

fn add_review_comment(
    repository: &Repository,
    number: u64,
    seed: crate::fixtures::ReviewCommentSeed,
) -> io::Result<()> {
    repository.ensure_running()?;
    let repo_urls = repository.urls();
    let urls = repo_urls.pull(number);
    let mut state = lock(&repository.app.state);
    require_pull_request(&state, repository, number)?;
    let user = seeded_nullable_user(&mut state, repository, seed.user.clone())?;
    let global_id = state.next_id();
    let id = crate::render::id(global_id);
    let review_id = checked_fixture_id(number, 100, "pull request review")?;
    let now = crate::state::now();
    let timestamp = crate::fixtures::parse_timestamp(&now, "review comment created_at")?;
    let mut comment = types::PullRequestReviewComment {
        copilot_code_review_severity: None,
        copilot_code_review_sources: Vec::new(),
        is_copilot_code_review: None,
        author_association: types::AuthorAssociation::None,
        body: String::new(),
        body_html: None,
        body_text: None,
        commit_id: "0000000000000000000000000000000000000000".to_owned(),
        created_at: timestamp,
        diff_hunk: "@@ -1 +1 @@".to_owned(),
        html_url: urls.review_comment_html(id),
        id,
        in_reply_to_id: None,
        line: None,
        links: types::PullRequestReviewCommentLinks {
            html: types::PullRequestReviewCommentLinksHtml {
                href: urls.review_comment_html(id),
            },
            pull_request: types::PullRequestReviewCommentLinksPullRequest {
                href: urls.api.clone(),
            },
            self_: types::PullRequestReviewCommentLinksSelf {
                href: repo_urls.review_comment(id),
            },
        },
        node_id: crate::render::node_id("PullRequestReviewComment", global_id),
        original_commit_id: "0000000000000000000000000000000000000000".to_owned(),
        original_line: None,
        original_position: Some(1),
        original_start_line: None,
        path: "README.md".to_owned(),
        position: Some(1),
        pull_request_review_id: Some(review_id),
        pull_request_url: urls.api.clone(),
        reactions: None,
        side: types::PullRequestReviewCommentSide::Right,
        start_line: None,
        start_side: None,
        subject_type: None,
        updated_at: crate::fixtures::parse_timestamp(&now, "review comment updated_at")?,
        url: repo_urls.review_comment(id),
        user,
    };
    seed.path.apply(&mut comment.path);
    seed.line.apply(&mut comment.line);
    seed.position.apply(&mut comment.position);
    seed.body.apply(&mut comment.body);
    if let crate::fixtures::SeedField::Present(id) = seed.pull_request_review_id {
        comment.pull_request_review_id = Some(id);
    }
    if let crate::fixtures::SeedField::Present(id) = seed.in_reply_to_id {
        comment.in_reply_to_id = Some(id);
    }
    if let crate::fixtures::SeedField::Present(value) = seed.created_at {
        comment.created_at = crate::fixtures::parse_timestamp(&value, "review comment created_at")?;
    }
    if let crate::fixtures::SeedField::Present(value) = seed.updated_at {
        comment.updated_at = crate::fixtures::parse_timestamp(&value, "review comment updated_at")?;
    }
    state.add_review_comment(&repository.owner, &repository.name, number, comment.clone());
    let pull = state
        .account(&repository.owner)
        .and_then(|account| account.repo(&repository.name))
        .and_then(|repo| repo.pull_requests.get(&number))
        .and_then(|pull| pull.data.clone());
    if let Some(pull) = pull {
        let request = repository.api_request();
        let mut ctx = crate::webhooks::events::Ctx::new(
            &mut state,
            &request,
            &repository.owner,
            &repository.name,
        );
        crate::webhooks::events::pull_request_review_comment::created(&mut ctx, &pull, &comment)
            .map_err(io::Error::other)?;
    }
    Ok(())
}

fn checked_fixture_id(number: u64, multiplier: u64, kind: &str) -> io::Result<i64> {
    let id = number
        .checked_mul(multiplier)
        .and_then(|value| value.checked_add(1))
        .ok_or_else(|| {
            io::Error::new(io::ErrorKind::InvalidInput, format!("{kind} id overflow"))
        })?;
    i64::try_from(id).map_err(|error| {
        io::Error::new(
            io::ErrorKind::InvalidInput,
            format!("invalid {kind} id: {error}"),
        )
    })
}

fn thread_comment_id(number: u64, thread_index: usize, comment_index: usize) -> io::Result<String> {
    let thread_offset = u64::try_from(thread_index)
        .map_err(|error| io::Error::new(io::ErrorKind::InvalidInput, error))?
        .checked_mul(100)
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "thread index overflow"))?;
    let comment_offset = u64::try_from(comment_index)
        .map_err(|error| io::Error::new(io::ErrorKind::InvalidInput, error))?
        .checked_add(1)
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "comment index overflow"))?;
    let id = number
        .checked_mul(1000)
        .and_then(|id| id.checked_add(thread_offset))
        .and_then(|id| id.checked_add(comment_offset))
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "thread comment id overflow"))?;
    Ok(crate::render::node_id("PullRequestReviewComment", id))
}

fn ensure_app_running(app: &App) -> io::Result<()> {
    if app.running.load(Ordering::Acquire) {
        Ok(())
    } else {
        Err(io::Error::new(
            io::ErrorKind::BrokenPipe,
            "server was stopped",
        ))
    }
}

mod plan;

/// The grant of an installation seeded without explicit permissions, with `secrets`.
fn seeded_with_secrets(
    secrets: Option<crate::fixtures::ActionsSecretsPermission>,
) -> crate::fixtures::InstallationPermissions {
    crate::fixtures::InstallationPermissions {
        secrets: secrets.map(crate::fixtures::PermissionLevel::from),
        ..crate::fixtures::InstallationPermissions::SEEDED
    }
}
