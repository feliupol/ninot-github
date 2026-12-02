//! Operation handlers and their registry.

use std::sync::Mutex;

use crate::api::{ApiRequest, ApiResult};
use crate::operation::{Operation, OperationInfo, ops};
use crate::state::State;
use ninot_common::git;

/// Author and committer of the commits the fake makes itself, such as a new repository's
/// README and the tags of a release.
pub(crate) const BOT: git::Bot = git::Bot {
    name: "ninot-github",
    email: "ninot-github@localhost",
};

mod actions;
mod actions_artifacts;
mod actions_caches;
mod actions_config;
mod actions_control;
mod actions_org;
mod actions_secrets;
pub(crate) mod actions_service;
mod actions_variables;
mod actions_workflow_files;
mod actions_workflows;
mod apps;
mod check_suites;
mod checks;
pub(crate) mod checks_model;
mod content_root;
mod diff_media;
mod diff_patch;
mod diff_text;
mod environments;
mod gists;
mod git_blobs;
mod git_commits;
mod git_data;
mod git_store;
mod git_tags;
mod git_trees;
mod hooks;
pub(crate) mod issues;
mod meta;
pub(crate) mod oauth;
mod org_members;
mod org_support;
mod orgs;
mod pull_branch;
pub(crate) mod pull_git;
mod pull_review_comment_model;
mod pull_review_comments;
mod pull_reviews;
pub(crate) mod pulls;
pub(crate) mod reactions;
pub mod releases;
mod repo_admin;
pub mod repos;
mod rulesets;
pub(crate) mod runner_service;
mod runners;
pub(crate) mod search;
mod search_git;
mod search_more;
pub(crate) mod status_model;
mod team_members;
mod team_repos;
mod teams;
pub(crate) mod timeline;
mod users;
mod users_profile;

/// Implemented by the generated type of every operation the fake supports.
pub trait Handler: Operation {
    fn handle(state: &Mutex<State>, request: &ApiRequest) -> ApiResult;
}

/// Function pointer to a handler.
pub type HandlerFn = fn(&Mutex<State>, &ApiRequest) -> ApiResult;

macro_rules! registry {
    ($($op:ty),* $(,)?) => {
        /// Operations that have a handler.
        pub static IMPLEMENTED: &[&OperationInfo] = &[$(<$op as Operation>::INFO),*];

        /// The handler of an operation, if it has one.
        pub fn handler(info: &OperationInfo) -> Option<HandlerFn> {
            $(if info == <$op as Operation>::INFO {
                return Some(<$op as Handler>::handle);
            })*
            None
        }
    };
}

registry![
    ops::ReposGetAllTopics,
    ops::ReposReplaceAllTopics,
    ops::ActionsGetGithubActionsPermissionsRepository,
    ops::ActionsSetGithubActionsPermissionsRepository,
    ops::ActionsGetGithubActionsDefaultWorkflowPermissionsRepository,
    ops::ActionsSetGithubActionsDefaultWorkflowPermissionsRepository,
    ops::ReposGetEnvironment,
    ops::ReposCreateOrUpdateEnvironment,
    ops::ReposListDeploymentBranchPolicies,
    ops::ReposCreateDeploymentBranchPolicy,
    ops::ActionsGetEnvironmentPublicKey,
    ops::ActionsListEnvironmentSecrets,
    ops::ActionsCreateOrUpdateEnvironmentSecret,
    ops::ReposGetRepoRulesets,
    ops::ReposGetRepoRuleset,
    ops::ReposCreateRepoRuleset,
    ops::ReposUpdateRepoRuleset,
    ops::GistsList,
    ops::GistsCreate,
    ops::AppsGetRepoInstallation,
    ops::AppsCreateInstallationAccessToken,
    ops::AppsListInstallations,
    ops::AppsListReposAccessibleToInstallation,
    ops::AppsListInstallationsForAuthenticatedUser,
    ops::AppsListInstallationReposForAuthenticatedUser,
    ops::MetaRoot,
    ops::MetaGetZen,
    ops::RateLimitGet,
    ops::OrgsGet,
    ops::UsersGetAuthenticated,
    ops::UsersGetByUsername,
    ops::ReposCreateForAuthenticatedUser,
    ops::ReposCreateInOrg,
    ops::ReposGet,
    ops::ReposListForAuthenticatedUser,
    ops::ReposListForOrg,
    ops::ReposListForUser,
    ops::ReposUpdate,
    ops::ReposDelete,
    ops::ReposTransfer,
    ops::GitGetRef,
    ops::GitCreateRef,
    ops::GitListMatchingRefs,
    ops::GitCreateBlob,
    ops::GitGetBlob,
    ops::GitCreateCommit,
    ops::GitGetCommit,
    ops::GitUpdateRef,
    ops::GitCreateTag,
    ops::GitGetTag,
    ops::GitCreateTree,
    ops::GitGetTree,
    ops::ReposGetCommit,
    ops::ReposListBranches,
    ops::ActionsListWorkflowRunsForRepo,
    ops::ActionsGetWorkflowRun,
    ops::ActionsReRunWorkflow,
    ops::ActionsReRunWorkflowFailedJobs,
    ops::ActionsListRepoWorkflows,
    ops::ActionsGetWorkflow,
    ops::ActionsDisableWorkflow,
    ops::ActionsEnableWorkflow,
    ops::ActionsCreateWorkflowDispatch,
    ops::ActionsListWorkflowRuns,
    ops::ActionsCancelWorkflowRun,
    ops::ActionsForceCancelWorkflowRun,
    ops::ActionsReRunJobForWorkflowRun,
    ops::ActionsGetWorkflowRunAttempt,
    ops::ActionsListJobsForWorkflowRunAttempt,
    ops::ActionsDeleteWorkflowRun,
    ops::ActionsListArtifactsForRepo,
    ops::ActionsGetArtifact,
    ops::ActionsDeleteArtifact,
    ops::ActionsDownloadArtifact,
    ops::ActionsListWorkflowRunArtifacts,
    ops::ActionsGetActionsCacheList,
    ops::ActionsDeleteActionsCacheById,
    ops::ActionsDeleteActionsCacheByKey,
    ops::MetaGet,
    ops::ActionsGetRepoPublicKey,
    ops::ActionsListRepoSecrets,
    ops::ActionsGetRepoSecret,
    ops::ActionsCreateOrUpdateRepoSecret,
    ops::ActionsDeleteRepoSecret,
    ops::ActionsDeleteEnvironmentSecret,
    ops::ActionsListRepoVariables,
    ops::ActionsCreateRepoVariable,
    ops::ActionsGetRepoVariable,
    ops::ActionsUpdateRepoVariable,
    ops::ActionsDeleteRepoVariable,
    ops::ActionsListEnvironmentVariables,
    ops::ActionsCreateEnvironmentVariable,
    ops::ActionsGetEnvironmentVariable,
    ops::ActionsUpdateEnvironmentVariable,
    ops::ActionsDeleteEnvironmentVariable,
    ops::ActionsGetOrgPublicKey,
    ops::ActionsListOrgSecrets,
    ops::ActionsGetOrgSecret,
    ops::ActionsCreateOrUpdateOrgSecret,
    ops::ActionsDeleteOrgSecret,
    ops::ActionsListSelectedReposForOrgSecret,
    ops::ActionsListOrgVariables,
    ops::ActionsCreateOrgVariable,
    ops::ActionsGetOrgVariable,
    ops::ActionsUpdateOrgVariable,
    ops::ActionsDeleteOrgVariable,
    ops::ActionsListSelectedReposForOrgVariable,
    ops::ActionsListJobsForWorkflowRun,
    ops::ActionsGetJobForWorkflowRun,
    ops::ActionsDownloadJobLogsForWorkflowRun,
    ops::ActionsDownloadWorkflowRunLogs,
    ops::ChecksListForRef,
    ops::ChecksGet,
    ops::ChecksCreate,
    ops::ChecksUpdate,
    ops::ChecksListAnnotations,
    ops::ChecksRerequestRun,
    ops::ChecksCreateSuite,
    ops::ChecksSetSuitesPreferences,
    ops::ChecksGetSuite,
    ops::ChecksListForSuite,
    ops::ChecksRerequestSuite,
    ops::ChecksListSuitesForRef,
    ops::ReposListCommitStatusesForRef,
    ops::ReposGetCombinedStatusForRef,
    ops::ReposListPullRequestsAssociatedWithCommit,
    ops::ReposGetBranch,
    ops::ReposGetBranchRules,
    ops::ReposGetContent,
    ops::ReposCreateOrUpdateFileContents,
    ops::ReposCompareCommits,
    ops::ReposCreateRelease,
    ops::ReposListReleases,
    ops::ReposGetLatestRelease,
    ops::ReposGetReleaseByTag,
    ops::ReposGetRelease,
    ops::ReposUpdateRelease,
    ops::ReposDeleteRelease,
    ops::ReposListReleaseAssets,
    ops::PullsGet,
    ops::PullsUpdate,
    ops::PullsList,
    ops::PullsCreate,
    ops::PullsCreateReview,
    ops::PullsListReviews,
    ops::PullsListRequestedReviewers,
    ops::PullsRequestReviewers,
    ops::PullsRemoveRequestedReviewers,
    ops::PullsListCommits,
    ops::PullsListFiles,
    ops::PullsListReviewCommentsForRepo,
    ops::PullsGetReviewComment,
    ops::PullsUpdateReviewComment,
    ops::PullsDeleteReviewComment,
    ops::PullsCreateReviewComment,
    ops::PullsCreateReplyForReviewComment,
    ops::PullsCheckIfMerged,
    ops::PullsGetReview,
    ops::PullsUpdateReview,
    ops::PullsDeletePendingReview,
    ops::PullsListCommentsForReview,
    ops::PullsDismissReview,
    ops::PullsSubmitReview,
    ops::PullsUpdateBranch,
    ops::IssuesListEventsForTimeline,
    ops::IssuesListEvents,
    ops::IssuesListEventsForRepo,
    ops::IssuesGetEvent,
    ops::IssuesListComments,
    ops::PullsListReviewComments,
    ops::IssuesAddLabels,
    ops::IssuesCreateComment,
    ops::IssuesCreate,
    ops::IssuesListForRepo,
    ops::IssuesGet,
    ops::IssuesListLabelsForRepo,
    ops::IssuesListLabelsOnIssue,
    ops::IssuesUpdate,
    ops::IssuesAddAssignees,
    ops::IssuesRemoveAssignees,
    ops::IssuesListAssignees,
    ops::IssuesCheckUserCanBeAssigned,
    ops::IssuesCheckUserCanBeAssignedToIssue,
    ops::IssuesSetLabels,
    ops::IssuesRemoveAllLabels,
    ops::IssuesRemoveLabel,
    ops::IssuesCreateLabel,
    ops::IssuesGetLabel,
    ops::IssuesUpdateLabel,
    ops::IssuesDeleteLabel,
    ops::IssuesListMilestones,
    ops::IssuesCreateMilestone,
    ops::IssuesGetMilestone,
    ops::IssuesUpdateMilestone,
    ops::IssuesDeleteMilestone,
    ops::IssuesListLabelsForMilestone,
    ops::IssuesGetComment,
    ops::IssuesUpdateComment,
    ops::IssuesDeleteComment,
    ops::IssuesListCommentsForRepo,
    ops::IssuesLock,
    ops::IssuesUnlock,
    ops::IssuesList,
    ops::IssuesListForOrg,
    ops::IssuesListForAuthenticatedUser,
    ops::SearchIssuesAndPullRequests,
    ops::SearchRepos,
    ops::PullsMerge,
    ops::GitDeleteRef,
    ops::ReposUploadReleaseAsset,
    ops::ReposGetReleaseAsset,
    ops::ReposDeleteReleaseAsset,
    ops::ReposCreateWebhook,
    ops::ReposListWebhooks,
    ops::ReposGetWebhook,
    ops::ReposUpdateWebhook,
    ops::ReposDeleteWebhook,
    ops::ReposPingWebhook,
    ops::ReposListWebhookDeliveries,
    ops::ActionsCreateRegistrationTokenForOrg,
    ops::ActionsCreateRemoveTokenForOrg,
    ops::ActionsGenerateRunnerJitconfigForOrg,
    ops::ActionsListSelfHostedRunnersForOrg,
    ops::ActionsGetSelfHostedRunnerForOrg,
    ops::ActionsDeleteSelfHostedRunnerFromOrg,
    ops::ActionsListLabelsForSelfHostedRunnerForOrg,
    ops::ActionsAddCustomLabelsToSelfHostedRunnerForOrg,
    ops::ActionsSetCustomLabelsForSelfHostedRunnerForOrg,
    ops::ActionsRemoveAllCustomLabelsFromSelfHostedRunnerForOrg,
    ops::ActionsRemoveCustomLabelFromSelfHostedRunnerForOrg,
    ops::ActionsListSelfHostedRunnerGroupsForOrg,
    ops::ActionsCreateSelfHostedRunnerGroupForOrg,
    ops::ActionsGetSelfHostedRunnerGroupForOrg,
    ops::ActionsUpdateSelfHostedRunnerGroupForOrg,
    ops::ActionsDeleteSelfHostedRunnerGroupFromOrg,
    ops::ActionsSetSelfHostedRunnersInGroupForOrg,
    ops::OrgsList,
    ops::OrgsUpdate,
    ops::OrgsListAppInstallations,
    ops::OrgsListMembers,
    ops::OrgsCheckMembershipForUser,
    ops::OrgsRemoveMember,
    ops::OrgsGetMembershipForUser,
    ops::OrgsSetMembershipForUser,
    ops::OrgsRemoveMembershipForUser,
    ops::OrgsListOutsideCollaborators,
    ops::TeamsList,
    ops::TeamsCreate,
    ops::TeamsGetByName,
    ops::TeamsUpdateInOrg,
    ops::TeamsDeleteInOrg,
    ops::TeamsListMembersInOrg,
    ops::TeamsGetMembershipForUserInOrg,
    ops::TeamsAddOrUpdateMembershipForUserInOrg,
    ops::TeamsRemoveMembershipForUserInOrg,
    ops::TeamsListReposInOrg,
    ops::TeamsCheckPermissionsForRepoInOrg,
    ops::TeamsAddOrUpdateRepoPermissionsInOrg,
    ops::TeamsRemoveRepoInOrg,
    ops::TeamsListChildInOrg,
    ops::TeamsListForAuthenticatedUser,
    ops::ReactionsListForIssue,
    ops::ReactionsCreateForIssue,
    ops::ReactionsDeleteForIssue,
    ops::ReactionsListForIssueComment,
    ops::ReactionsCreateForIssueComment,
    ops::ReactionsDeleteForIssueComment,
    ops::ReactionsListForPullRequestReviewComment,
    ops::ReactionsCreateForPullRequestReviewComment,
    ops::ReactionsDeleteForPullRequestComment,
    ops::ReactionsListForRelease,
    ops::ReactionsCreateForRelease,
    ops::ReactionsDeleteForRelease,
    ops::UsersUpdateAuthenticated,
    ops::UsersListEmailsForAuthenticatedUser,
    ops::UsersListPublicSshKeysForAuthenticatedUser,
    ops::UsersCreatePublicSshKeyForAuthenticatedUser,
    ops::UsersListPublicKeysForUser,
    ops::UsersFollow,
    ops::UsersListFollowersForUser,
    ops::UsersGetById,
    ops::UsersList,
    ops::SearchUsers,
    ops::SearchLabels,
    ops::SearchTopics,
    ops::SearchCommits,
    ops::SearchCode,
];
