//! Repository permissions a GitHub App installation grants.
//!
//! Source: <https://docs.github.com/en/rest/apps/apps#create-an-installation-access-token-for-an-app>

use serde::{Deserialize, Serialize};

use crate::permissions::Access;
use crate::types;

/// Access level of one GitHub App permission.
#[derive(Clone, Copy, Debug, Eq, PartialEq, PartialOrd, Ord, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum PermissionLevel {
    Read,
    Write,
}

impl PermissionLevel {
    fn access(self) -> Access {
        match self {
            Self::Read => Access::Read,
            Self::Write => Access::Write,
        }
    }
}

impl From<super::ActionsSecretsPermission> for PermissionLevel {
    fn from(permission: super::ActionsSecretsPermission) -> Self {
        match permission {
            super::ActionsSecretsPermission::Read => Self::Read,
            super::ActionsSecretsPermission::Write => Self::Write,
        }
    }
}

/// Repository permissions of a GitHub App installation, named as GitHub's App permissions.
///
/// An omitted permission is not granted, except `metadata`, which GitHub always grants for
/// reading.
/// Source: <https://docs.github.com/en/apps/creating-github-apps/registering-a-github-app/choosing-permissions-for-a-github-app#repository-permissions-for-metadata>
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct InstallationPermissions {
    pub actions: Option<PermissionLevel>,
    pub administration: Option<PermissionLevel>,
    pub checks: Option<PermissionLevel>,
    pub contents: Option<PermissionLevel>,
    pub environments: Option<PermissionLevel>,
    pub issues: Option<PermissionLevel>,
    pub metadata: Option<PermissionLevel>,
    pub pull_requests: Option<PermissionLevel>,
    pub repository_hooks: Option<PermissionLevel>,
    pub secrets: Option<PermissionLevel>,
    pub statuses: Option<PermissionLevel>,
    /// GitHub only grants `write`.
    pub workflows: Option<PermissionLevel>,
}

impl InstallationPermissions {
    /// The grant of an installation seeded without explicit permissions.
    pub const SEEDED: Self = Self {
        actions: None,
        administration: None,
        checks: Some(PermissionLevel::Write),
        contents: Some(PermissionLevel::Write),
        environments: None,
        issues: Some(PermissionLevel::Write),
        metadata: Some(PermissionLevel::Read),
        pull_requests: Some(PermissionLevel::Write),
        repository_hooks: None,
        secrets: None,
        statuses: None,
        workflows: None,
    };

    /// Each permission by its API name, with `metadata` at least `read`.
    fn levels(&self) -> [(&'static str, Option<PermissionLevel>); 12] {
        [
            ("actions", self.actions),
            ("administration", self.administration),
            ("checks", self.checks),
            ("contents", self.contents),
            ("environments", self.environments),
            ("issues", self.issues),
            ("metadata", self.metadata.max(Some(PermissionLevel::Read))),
            ("pull_requests", self.pull_requests),
            ("repository_hooks", self.repository_hooks),
            ("secrets", self.secrets),
            ("statuses", self.statuses),
            ("workflows", self.workflows),
        ]
    }

    /// Rejects a level GitHub does not offer for a permission.
    pub fn validate(&self) -> Result<(), String> {
        if self.workflows == Some(PermissionLevel::Read) {
            return Err("the workflows permission is write only".to_owned());
        }
        Ok(())
    }

    /// Whether every permission is at most what `grant` allows.
    pub(crate) fn within(&self, grant: &Self) -> bool {
        self.levels()
            .iter()
            .zip(grant.levels())
            .all(|((_, requested), (_, granted))| *requested <= granted)
    }

    /// The granted permissions and their access, as installation tokens carry them.
    pub(crate) fn grants(&self) -> impl Iterator<Item = (&'static str, Access)> {
        self.levels()
            .into_iter()
            .filter_map(|(name, level)| Some((name, level?.access())))
    }

    /// The permissions an access token request names, or `None` when it names a permission no
    /// installation of the fake can hold.
    pub(crate) fn from_api(requested: &types::AppPermissions) -> Option<Self> {
        let encoded = serde_json::to_string(requested).ok()?;
        serde_json::from_str(&encoded).ok()
    }

    /// The permissions as the API shows them.
    pub(crate) fn as_api(&self) -> types::AppPermissions {
        use PermissionLevel::{Read, Write};
        macro_rules! level {
            ($field:ident, $api:ident) => {
                self.$field.map(|level| match level {
                    Read => types::$api::Read,
                    Write => types::$api::Write,
                })
            };
        }
        types::AppPermissions {
            actions: level!(actions, AppPermissionsActions),
            administration: level!(administration, AppPermissionsAdministration),
            checks: level!(checks, AppPermissionsChecks),
            contents: level!(contents, AppPermissionsContents),
            environments: level!(environments, AppPermissionsEnvironments),
            issues: level!(issues, AppPermissionsIssues),
            metadata: Some(if self.metadata == Some(Write) {
                types::AppPermissionsMetadata::Write
            } else {
                types::AppPermissionsMetadata::Read
            }),
            pull_requests: level!(pull_requests, AppPermissionsPullRequests),
            repository_hooks: level!(repository_hooks, AppPermissionsRepositoryHooks),
            secrets: level!(secrets, AppPermissionsSecrets),
            statuses: level!(statuses, AppPermissionsStatuses),
            workflows: self
                .workflows
                .map(|_| types::AppPermissionsWorkflows::Write),
            ..Default::default()
        }
    }
}
