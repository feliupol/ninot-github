//! Compares each webhook the fake delivers with the octokit example of that event.
//!
//! Examples are the bytes in `spec/webhook-examples`, pinned to the commit in
//! `spec/webhooks/SOURCE`. Comparison is structural: every object key in the example must
//! has every schema-required example key with a compatible JSON type. Optional keys and array
//! contents are ignored. `null` is compatible with the other side when the schema allows null.
//! Keys the payload adds are printed and do not fail the test.

mod collect;
mod compare;
mod schema;

#[path = "../common/mod.rs"]
mod common;

use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

use serde_json::Value;

const ROOT: &str = env!("CARGO_MANIFEST_DIR");

/// `(event, action, path, reason)`. `*` matches every event or action.
///
/// A path is dotted from the payload root (`repository.created_at`).
const TOLERATED: &[(&str, &str, &str, &str)] = &[
    (
        "*",
        "*",
        "installation",
        "Example was delivered to a GitHub App installation; this hook is a user webhook.",
    ),
    (
        "*",
        "*",
        "organization",
        "Example repository belongs to an organization; the fixture repository is a user repository.",
    ),
    (
        "push",
        "",
        "repository.created_at",
        "The pinned example encodes this date as a number; the webhook schema requires a date string.",
    ),
    (
        "push",
        "",
        "repository.pushed_at",
        "The pinned example encodes this date as a number; the webhook schema requires a date string.",
    ),
];

/// Delivered pairs whose example file is `<event>/<action>.payload.json`, or
/// `<event>/payload.json` when `action` is empty. `workflow_job` `completed` is the
/// success example: this pin has no `completed.payload.json`.
const COMPARED: &[(&str, &str)] = &[
    ("check_run", "completed"),
    ("check_run", "created"),
    ("check_run", "rerequested"),
    ("check_suite", "requested"),
    ("check_suite", "rerequested"),
    ("create", ""),
    ("delete", ""),
    ("issue_comment", "created"),
    ("issue_comment", "deleted"),
    ("issue_comment", "edited"),
    ("issues", "assigned"),
    ("issues", "demilestoned"),
    ("issues", "edited"),
    ("issues", "labeled"),
    ("issues", "locked"),
    ("issues", "milestoned"),
    ("issues", "opened"),
    ("issues", "reopened"),
    ("issues", "unassigned"),
    ("issues", "unlabeled"),
    ("issues", "unlocked"),
    ("ping", ""),
    ("pull_request", "closed"),
    ("pull_request", "labeled"),
    ("pull_request", "opened"),
    ("pull_request", "reopened"),
    ("pull_request", "review_requested"),
    ("pull_request", "synchronize"),
    ("pull_request_review", "submitted"),
    ("pull_request_review_comment", "created"),
    ("push", ""),
    ("release", "created"),
    ("release", "deleted"),
    ("release", "edited"),
    ("release", "prereleased"),
    ("release", "published"),
    ("status", ""),
    ("workflow_job", "completed"),
    ("workflow_job", "in_progress"),
    ("workflow_job", "queued"),
    ("workflow_job", "waiting"),
    ("workflow_run", "completed"),
    ("workflow_run", "requested"),
];

/// The fake emits these, and the pinned commit ships no example payload for them.
const NO_EXAMPLE: &[(&str, &str)] = &[
    ("issues", "closed"),
    ("pull_request", "edited"),
    ("release", "unpublished"),
    ("workflow_run", "in_progress"),
];

/// Schemas are pinned for these actions, but the fake never emits them.
const NOT_EMITTED: &[(&str, &str)] = &[("check_suite", "completed"), ("release", "released")];

#[test]
fn delivered_payloads_match_their_schemas_and_octokit_examples() {
    let deliveries = collect::collect();
    schema::assert_valid(&deliveries);
    let mut payloads = BTreeMap::new();
    for delivery in deliveries {
        let payload = delivery.payload();
        let action = payload["action"].as_str().unwrap_or_default().to_owned();
        payloads.entry((delivery.event, action)).or_insert(payload);
    }
    for (event, action) in NOT_EMITTED {
        assert!(
            !payloads.contains_key(&((*event).to_owned(), (*action).to_owned())),
            "{event} {action} is now emitted and needs an example comparison"
        );
    }
    for (event, action) in NO_EXAMPLE {
        assert!(
            payloads.contains_key(&((*event).to_owned(), (*action).to_owned())),
            "missing delivery {event} {action} (no example at this pin)"
        );
    }
    let schemas = compare::Index::load(&PathBuf::from(ROOT).join("spec/webhooks"));
    let mut failures = Vec::new();
    let mut extras = BTreeSet::new();
    for (event, action) in COMPARED {
        let payload = payloads
            .get(&((*event).to_owned(), (*action).to_owned()))
            .unwrap_or_else(|| panic!("missing delivery {event} {action} in {}", names(&payloads)));
        let example = compare::read_json(&example_path(event, action));
        let schema_path = schema_path(event, action);
        let schema = schemas.files.get(&schema_path).unwrap_or_else(|| {
            panic!("missing schema {schema_path}");
        });
        let root = [compare::At {
            base: compare::id_base(schema),
            schema,
        }];
        compare::compare(
            event,
            action,
            "",
            &example,
            payload,
            &root,
            &schemas,
            &mut failures,
            &mut extras,
        );
    }
    let extra_list: Vec<_> = extras.into_iter().collect();
    eprintln!(
        "extra keys the fake adds ({}):\n{}",
        extra_list.len(),
        extra_list.join("\n")
    );
    assert!(
        failures.is_empty(),
        "{} fidelity mismatches:\n{}",
        failures.len(),
        failures.join("\n")
    );
}

fn names(payloads: &BTreeMap<(String, String), Value>) -> String {
    payloads
        .keys()
        .map(|(event, action)| format!("{event}/{action}"))
        .collect::<Vec<_>>()
        .join(", ")
}

fn example_path(event: &str, action: &str) -> PathBuf {
    let rel = if action.is_empty() {
        format!("{event}/payload.json")
    } else if event == "workflow_job" && action == "completed" {
        "workflow_job/completed.success.with-organization.payload.json".to_owned()
    } else {
        format!("{event}/{action}.payload.json")
    };
    PathBuf::from(ROOT)
        .join("spec/webhook-examples/api.github.com")
        .join(rel)
}

fn schema_path(event: &str, action: &str) -> String {
    if action.is_empty() {
        format!("{event}/event.schema.json")
    } else {
        format!("{event}/{action}.schema.json")
    }
}

pub(crate) fn tolerated(event: &str, action: &str, path: &str) -> bool {
    TOLERATED
        .iter()
        .any(|(want_event, want_action, want_path, _)| {
            (*want_event == "*" || *want_event == event)
                && (*want_action == "*" || *want_action == action)
                && *want_path == path
        })
}
