//! The integration tests of the fake, as modules of one test binary: each file under
//! `tests/` would otherwise link its own copy of the crate and its dependencies.

#[path = "../common/mod.rs"]
mod common;

mod actions_service;
mod apps;
mod checks;
mod conditional_requests;
mod diff_render;
mod faults;
mod git;
mod git_data;
mod git_objects;
mod graphql;
mod graphql_issues;
mod issue_events;
mod issues;
mod oauth;
mod octokit_fixtures;
mod operations;
mod pull_history;
mod pull_reviews;
mod pulls;
mod rate_limits;
mod reactions;
mod releases;
mod repo_setup;
mod repos;
mod runner_e2e;
mod runners;
mod search_more;
mod server;
mod users;
mod webhook_events;
mod webhook_events_rest;
mod webhooks;
