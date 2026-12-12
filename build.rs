//! Generates typed REST request and response models from the pinned GitHub OpenAPI description,
//! webhook payload types from the pinned octokit/webhooks schemas, and GraphQL enums and input
//! objects from the pinned GraphQL schema. The operation table comes from
//! [`ninot_common::spec`].

#![allow(
    clippy::disallowed_types,
    clippy::disallowed_macros,
    clippy::disallowed_methods,
    reason = "the untyped-JSON ban covers src/ only; codegen walks the raw spec"
)]
#![cfg_attr(dylint_lib = "untyped_json", allow(untyped_json))]

use std::collections::{BTreeMap, BTreeSet};
use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::str::FromStr;

use proc_macro2::TokenStream;
use quote::ToTokens;
use schemars::schema::Schema;
use serde::Deserialize;
use serde_json::{Value, json};
use typify::{TypeSpaceImpl, TypeSpaceSettings};

const SPEC: &str = "spec/api.github.com.json";

/// GitHub's GraphQL schema, pinned by `cargo references update`.
const GRAPHQL_SCHEMA: &str = "spec/schema.docs.graphql";

/// Corrections to component schemas where the spec is looser than GitHub.
const OVERRIDES: &str = "spec/overrides.json";

/// Component schemas the handlers return. Their Rust types, and those of every schema they
/// reference, are generated into `types`.
const RESPONSE_SCHEMAS: [&str; 37] = [
    "actions-public-key",
    "actions-secret",
    "basic-error",
    "base-gist",
    "blob",
    "branch-with-protection",
    "commit",
    "commit-comparison",
    "content-directory",
    "content-file",
    "content-submodule",
    "content-symlink",
    "full-repository",
    "git-commit",
    "git-ref",
    "git-tag",
    "git-tree",
    "hook",
    "hook-delivery-item",
    "issue-search-result-item",
    "minimal-repository",
    "organization-full",
    "public-user",
    "rate-limit-overview",
    "release",
    "release-asset",
    "repository",
    "root",
    "short-blob",
    "short-branch",
    "simple-user",
    "validation-error",
    "email",
    "key",
    "key-simple",
    "private-user",
    "reaction",
];

/// Supported operations whose JSON request models are generated alongside their responses.
const REQUEST_OPERATIONS: [&str; 49] = [
    "actions/create-or-update-repo-secret",
    "actions/create-workflow-dispatch",
    "actions/re-run-job-for-workflow-run",
    "actions/re-run-workflow",
    "actions/re-run-workflow-failed-jobs",
    "apps/create-installation-access-token",
    "checks/create",
    "checks/create-suite",
    "checks/set-suites-preferences",
    "checks/update",
    "gists/create",
    "git/create-blob",
    "git/create-commit",
    "git/create-ref",
    "git/create-tag",
    "git/create-tree",
    "git/update-ref",
    "issues/add-labels",
    "issues/create",
    "issues/create-comment",
    "pulls/create",
    "pulls/create-review",
    "pulls/merge",
    "pulls/remove-requested-reviewers",
    "pulls/request-reviewers",
    "pulls/update",
    "repos/create-for-authenticated-user",
    "repos/create-in-org",
    "repos/create-or-update-file-contents",
    "repos/create-release",
    "repos/create-webhook",
    "repos/transfer",
    "repos/update",
    "repos/update-release",
    "repos/update-webhook",
    "actions/create-or-update-environment-secret",
    "actions/set-github-actions-default-workflow-permissions-repository",
    "actions/set-github-actions-permissions-repository",
    "repos/create-deployment-branch-policy",
    "repos/create-or-update-environment",
    "repos/create-repo-ruleset",
    "repos/replace-all-topics",
    "repos/update-repo-ruleset",
    "reactions/create-for-issue",
    "reactions/create-for-issue-comment",
    "reactions/create-for-pull-request-review-comment",
    "reactions/create-for-release",
    "users/create-public-ssh-key-for-authenticated-user",
    "users/update-authenticated",
];

/// Supported REST operations whose JSON response models are used by handlers.
const RESPONSE_OPERATIONS: [&str; 104] = [
    "actions/create-or-update-repo-secret",
    "actions/create-workflow-dispatch",
    "actions/get-repo-public-key",
    "actions/get-repo-secret",
    "actions/list-repo-secrets",
    "actions/get-job-for-workflow-run",
    "actions/get-workflow",
    "actions/get-workflow-run",
    "actions/get-workflow-run-attempt",
    "actions/list-jobs-for-workflow-run",
    "actions/list-jobs-for-workflow-run-attempt",
    "actions/list-repo-workflows",
    "actions/list-workflow-runs",
    "actions/list-workflow-runs-for-repo",
    "actions/cancel-workflow-run",
    "actions/force-cancel-workflow-run",
    "actions/re-run-job-for-workflow-run",
    "actions/re-run-workflow",
    "actions/re-run-workflow-failed-jobs",
    "actions/get-artifact",
    "actions/list-artifacts-for-repo",
    "actions/list-workflow-run-artifacts",
    "actions/get-actions-cache-list",
    "actions/delete-actions-cache-by-key",
    "apps/create-installation-access-token",
    "apps/get-repo-installation",
    "apps/list-installations-for-authenticated-user",
    "checks/create",
    "checks/create-suite",
    "checks/get",
    "checks/get-suite",
    "checks/list-annotations",
    "checks/list-for-ref",
    "checks/list-for-suite",
    "checks/list-suites-for-ref",
    "checks/rerequest-run",
    "checks/rerequest-suite",
    "checks/set-suites-preferences",
    "checks/update",
    "gists/create",
    "git/create-blob",
    "git/create-commit",
    "git/create-ref",
    "git/create-tag",
    "git/create-tree",
    "git/get-blob",
    "git/get-commit",
    "git/get-tag",
    "git/get-tree",
    "git/update-ref",
    "issues/add-labels",
    "issues/create",
    "issues/create-comment",
    "issues/get",
    "issues/list-for-repo",
    "issues/list-labels-for-repo",
    "issues/list-comments",
    "issues/list-events-for-timeline",
    "pulls/create",
    "pulls/create-review",
    "pulls/get",
    "pulls/list",
    "pulls/list-commits",
    "pulls/list-files",
    "pulls/list-reviews",
    "pulls/list-review-comments",
    "pulls/list-requested-reviewers",
    "pulls/merge",
    "pulls/remove-requested-reviewers",
    "pulls/request-reviewers",
    "pulls/update",
    "repos/create-for-authenticated-user",
    "repos/create-in-org",
    "repos/create-or-update-file-contents",
    "repos/create-release",
    "repos/create-webhook",
    "repos/transfer",
    "repos/update",
    "repos/update-release",
    "repos/update-webhook",
    "repos/get-combined-status-for-ref",
    "repos/list-commit-statuses-for-ref",
    "repos/list-pull-requests-associated-with-commit",
    "search/issues-and-pull-requests",
    "search/repos",
    "actions/get-environment-public-key",
    "actions/get-github-actions-default-workflow-permissions-repository",
    "actions/get-github-actions-permissions-repository",
    "actions/list-environment-secrets",
    "repos/create-deployment-branch-policy",
    "repos/create-or-update-environment",
    "repos/create-repo-ruleset",
    "repos/get-environment",
    "repos/get-repo-ruleset",
    "repos/get-repo-rulesets",
    "repos/list-deployment-branch-policies",
    "repos/replace-all-topics",
    "repos/update-repo-ruleset",
    "repos/get-all-topics",
    "search/code",
    "search/commits",
    "search/labels",
    "search/topics",
    "search/users",
];

/// Payload schemas from octokit/webhooks, `payload-schemas/api.github.com` of the commit in
/// `spec/webhooks/SOURCE`. The reference pins fix the aggregate and per-action
/// schemas of every event this fake delivers, and the schemas they reference. Each event schema
/// becomes a payload type, such as `PushEvent` or `PullRequestOpened`.
const WEBHOOK_SCHEMAS: &str = "spec/webhooks";

/// Events whose aggregate schema is `<event>/event.schema.json`. The other events are published
/// as one schema per action, such as `pull_request/opened.schema.json`.
const WEBHOOK_EVENTS: [&str; 5] = ["create", "delete", "ping", "push", "status"];

/// Optional properties the payloads carry even when `null` or `[]`:
/// `(definition, JSON pointer to the object schema, property)`. octokit/webhooks'
/// `payload-examples/api.github.com/check_run/created.payload.json` shows an app's `events: []`
/// and a check run output's `title: null`; the pull request `auto_merge` and `merged_at` keep
/// the `null` the fake sends from its REST pull request.
const WEBHOOK_ALWAYS_SENT: [(&str, &str, &str); 6] = [
    ("app", "", "events"),
    (
        "check_run-completed",
        "/properties/check_run/properties/output",
        "title",
    ),
    (
        "check_run-created",
        "/properties/check_run/properties/output",
        "title",
    ),
    (
        "check_run-rerequested",
        "/properties/check_run/properties/output",
        "title",
    ),
    ("issue", "/properties/pull_request", "merged_at"),
    (
        "pull_request_review_comment-created",
        "/properties/pull_request",
        "auto_merge",
    ),
];

/// GitHub Apps data from github/docs, `src/github-apps/data/fpt-2022-11-28` of the commit in
/// `spec/permissions/SOURCE`, pinned in that file.
const PERMISSIONS: &str = "spec/permissions";

/// One operation as the GitHub Apps data lists it.
#[derive(Deserialize)]
struct DataOperation {
    verb: String,
    #[serde(rename = "requestPath")]
    request_path: String,
}

/// One operation under one permission, with the access it needs.
#[derive(Deserialize)]
struct PermissionOperation {
    #[serde(flatten)]
    operation: DataOperation,
    access: String,
    /// Whether an installation token can use the permission for this operation. The
    /// fine-grained PAT file omits it.
    #[serde(rename = "server-to-server", default)]
    server_to_server: bool,
    #[serde(rename = "user-to-server", default)]
    user_to_server: bool,
}

/// The operations of one permission.
#[derive(Deserialize)]
struct Permission {
    permissions: Vec<PermissionOperation>,
}

/// One token kind of the GitHub Apps data.
struct TokenKindData {
    /// Variant of the generated `TokenKind`.
    variant: &'static str,
    /// File listing the operations the kind can call.
    enabled: &'static str,
    /// File listing the permissions of those operations.
    permissions: &'static str,
    /// Whether a row of `permissions` applies to the kind.
    applies: fn(&PermissionOperation) -> bool,
}

const TOKEN_KINDS: [TokenKindData; 3] = [
    TokenKindData {
        variant: "Installation",
        enabled: "server-to-server-rest.json",
        permissions: "server-to-server-permissions.json",
        applies: |row| row.server_to_server,
    },
    TokenKindData {
        variant: "UserToServer",
        enabled: "user-to-server-rest.json",
        permissions: "server-to-server-permissions.json",
        applies: |row| row.user_to_server,
    },
    TokenKindData {
        variant: "FineGrainedPat",
        enabled: "fine-grained-pat.json",
        permissions: "fine-grained-pat-permissions.json",
        applies: |_| true,
    },
];

/// One correction to the component schema `schema` at the JSON pointer `path` inside it.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Override {
    schema: String,
    path: String,
    /// Properties to add, which must not exist yet.
    #[serde(default)]
    properties: serde_json::Map<String, Value>,
    /// Properties to mark required, which must exist.
    #[serde(default)]
    required: Vec<String>,
    /// The GitHub behaviour the override copies, and its source.
    #[allow(dead_code, reason = "documentation for readers of the overrides file")]
    reason: String,
}

fn main() {
    println!("cargo::rerun-if-changed={SPEC}");
    println!("cargo::rerun-if-changed={OVERRIDES}");
    println!("cargo::rerun-if-changed={WEBHOOK_SCHEMAS}");
    println!("cargo::rerun-if-changed={PERMISSIONS}");
    println!("cargo::rerun-if-changed={GRAPHQL_SCHEMA}");
    let mut spec: Value =
        serde_json::from_slice(&fs::read(SPEC).expect("cannot read the pinned spec"))
            .expect("the pinned spec is not valid JSON");
    let overrides: Vec<Override> =
        serde_json::from_slice(&fs::read(OVERRIDES).expect("cannot read the spec overrides"))
            .expect("the spec overrides are malformed");
    apply_overrides(&mut spec, overrides);
    // GitHub's issues/list-events returns the issue-event object, including closed and
    // reopened. The spec's issue-event-for-issue anyOf omits those variants.
    spec["components"]["schemas"]["issue-event-for-issue"]["anyOf"]
        .as_array_mut()
        .expect("issue-event-for-issue is an anyOf")
        .insert(0, json!({ "$ref": "#/components/schemas/issue-event" }));
    // An environment's `deployment_branch_policy` is set to `null` to let any branch deploy, as
    // its description says, but the schema it references is not nullable.
    spec["paths"]["/repos/{owner}/{repo}/environments/{environment_name}"]["put"]["requestBody"]
        ["content"]["application/json"]["schema"]["properties"]["deployment_branch_policy"]["nullable"] =
        Value::Bool(true);
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    // `validate` checks responses against this patched copy.
    fs::write(
        out.join("api.github.com.json"),
        serde_json::to_vec(&spec).unwrap(),
    )
    .expect("cannot write the patched spec");
    fs::write(
        out.join("operations.rs"),
        ninot_common::spec::operations(&spec),
    )
    .expect("cannot write the generated operations");
    fs::write(out.join("multi_segment.rs"), multi_segment_params(&spec))
        .expect("cannot write the multi-segment parameters");

    fs::write(out.join("permissions.rs"), permission_table(&spec))
        .expect("cannot write the generated permission table");

    let types = api_types(&spec);
    let file = syn::parse2(types).expect("the generated types are not valid Rust");
    fs::write(out.join("types.rs"), prettyplease::unparse(&file))
        .expect("cannot write the generated types");

    let (definitions, events) = webhook_definitions(Path::new(WEBHOOK_SCHEMAS));
    let typed = webhook_type_definitions(&definitions, &events);
    // `validate` checks payloads against this bundle.
    let bundle = json!({
        "$schema": "http://json-schema.org/draft-07/schema",
        "definitions": definitions,
    });
    fs::write(
        out.join("webhooks.json"),
        serde_json::to_vec(&bundle).unwrap(),
    )
    .expect("cannot write the webhook schemas");
    let file =
        syn::parse2(webhook_types(typed)).expect("the generated webhook types are not valid Rust");
    fs::write(out.join("webhook_types.rs"), prettyplease::unparse(&file))
        .expect("cannot write the generated webhook types");

    let sdl = fs::read_to_string(GRAPHQL_SCHEMA).expect("cannot read the pinned GraphQL schema");
    let file =
        syn::parse2(graphql_types(&sdl)).expect("the generated GraphQL types are not valid Rust");
    fs::write(out.join("graphql_types.rs"), prettyplease::unparse(&file))
        .expect("cannot write the generated GraphQL types");
}

/// Input objects the GraphQL resolvers deserialize their arguments into. Their Rust types, and
/// those of every input object they reference, are generated into `graphql_types`.
const GRAPHQL_INPUTS: [&str; 11] = [
    "AddCommentInput",
    "AddPullRequestReviewThreadReplyInput",
    "ConvertPullRequestToDraftInput",
    "CreateRepositoryInput",
    "DisablePullRequestAutoMergeInput",
    "EnablePullRequestAutoMergeInput",
    "MarkPullRequestReadyForReviewInput",
    "RepositoryOrder",
    "ResolveReviewThreadInput",
    "UpdateProjectV2ItemFieldValueInput",
    "AddProjectV2ItemByIdInput",
];

/// Rust types for every enum of GitHub's GraphQL schema and for [`GRAPHQL_INPUTS`], serialized
/// with the schema's names.
fn graphql_types(sdl: &str) -> TokenStream {
    use async_graphql_parser::types::{BaseType, Type, TypeKind, TypeSystemDefinition};

    let document = async_graphql_parser::parse_schema(sdl).expect("the GraphQL schema parses");
    let mut enums = BTreeMap::new();
    let mut inputs = BTreeMap::new();
    for definition in document.definitions {
        let TypeSystemDefinition::Type(definition) = definition else {
            continue;
        };
        let definition = definition.node;
        let name = definition.name.node.to_string();
        let description = definition.description.map(|text| text.node);
        match definition.kind {
            TypeKind::Enum(enumeration) => {
                let values: Vec<(String, Option<String>)> = enumeration
                    .values
                    .into_iter()
                    .map(|value| {
                        let value = value.node;
                        (
                            value.value.node.to_string(),
                            value.description.map(|text| text.node),
                        )
                    })
                    .collect();
                enums.insert(name, (description, values));
            }
            TypeKind::InputObject(input) => {
                let fields: Vec<(String, Type, Option<String>)> = input
                    .fields
                    .into_iter()
                    .map(|field| {
                        let field = field.node;
                        (
                            field.name.node.to_string(),
                            field.ty.node,
                            field.description.map(|text| text.node),
                        )
                    })
                    .collect();
                inputs.insert(name, (description, fields));
            }
            _ => {}
        }
    }

    fn named(ty: &Type) -> &str {
        match &ty.base {
            BaseType::Named(name) => name.as_str(),
            BaseType::List(item) => named(item),
        }
    }
    let mut wanted: BTreeSet<String> = BTreeSet::new();
    let mut pending: Vec<String> = GRAPHQL_INPUTS
        .iter()
        .map(|name| (*name).to_owned())
        .collect();
    while let Some(name) = pending.pop() {
        let (_, fields) = inputs
            .get(&name)
            .unwrap_or_else(|| panic!("{name} is not an input object of the GraphQL schema"));
        if wanted.insert(name) {
            pending.extend(
                fields
                    .iter()
                    .map(|(_, ty, _)| named(ty).to_owned())
                    .filter(|name| inputs.contains_key(name)),
            );
        }
    }

    let doc = |text: &Option<String>| {
        text.as_deref()
            .map(|text| quote::quote! { #[doc = #text] })
            .unwrap_or_default()
    };
    let mut items = TokenStream::new();
    for (name, (description, values)) in &enums {
        let ident = quote::format_ident!("{name}");
        let doc = doc(description);
        let variants = values.iter().map(|(value, description)| {
            let variant = enum_variant(value);
            let doc = description
                .as_deref()
                .map(|text| quote::quote! { #[doc = #text] })
                .unwrap_or_default();
            quote::quote! { #doc #[serde(rename = #value)] #variant }
        });
        let arms = values.iter().map(|(value, _)| {
            let variant = enum_variant(value);
            quote::quote! { Self::#variant => #value }
        });
        items.extend(quote::quote! {
            #doc
            #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
            pub enum #ident { #(#variants,)* }
            impl #ident {
                /// The value as the schema spells it.
                pub const fn as_str(self) -> &'static str {
                    match self { #(#arms,)* }
                }
            }
        });
    }
    for name in &wanted {
        let (description, fields) = &inputs[name];
        let ident = quote::format_ident!("{name}");
        let type_doc = doc(description);
        let fields = fields.iter().map(|(field, ty, description)| {
            let doc = doc(description);
            let rust = graphql_input_type(ty, &enums, &inputs);
            let member = quote::format_ident!("r#{}", snake_case(field));
            quote::quote! { #doc #[serde(rename = #field)] pub #member: #rust }
        });
        items.extend(quote::quote! {
            #type_doc
            #[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
            pub struct #ident { #(#fields,)* }
        });
    }
    quote::quote! {
        use serde::{Deserialize, Serialize};
        #items
    }
}

/// The Rust variant for a GraphQL enum value such as `CHANGES_REQUESTED`: `ChangesRequested`.
fn enum_variant(value: &str) -> proc_macro2::Ident {
    let mut name = String::new();
    for word in value.split('_').filter(|word| !word.is_empty()) {
        let mut chars = word.chars();
        name.extend(chars.next().map(|first| first.to_ascii_uppercase()));
        name.extend(chars.map(|rest| rest.to_ascii_lowercase()));
    }
    if name.starts_with(|first: char| first.is_ascii_digit()) || name == "Self" {
        name.insert(0, '_');
    }
    quote::format_ident!("{name}")
}

/// `snake_case` for a GraphQL field name such as `pullRequestId`.
fn snake_case(name: &str) -> String {
    let mut snake = String::new();
    for character in name.chars() {
        if character.is_ascii_uppercase() {
            if !snake.is_empty() {
                snake.push('_');
            }
            snake.push(character.to_ascii_lowercase());
        } else {
            snake.push(character);
        }
    }
    snake
}

/// The Rust type of an input field: nullable fields are `Option`, lists are `Vec`, and custom
/// scalars are strings except `CustomPropertyValue`, which is any JSON value.
fn graphql_input_type<E, I>(
    ty: &async_graphql_parser::types::Type,
    enums: &BTreeMap<String, E>,
    inputs: &BTreeMap<String, I>,
) -> TokenStream {
    use async_graphql_parser::types::BaseType;

    let base = match &ty.base {
        BaseType::List(item) => {
            let item = graphql_input_type(item, enums, inputs);
            quote::quote! { Vec<#item> }
        }
        BaseType::Named(name) => match name.as_str() {
            "Int" => quote::quote! { i64 },
            "Float" => quote::quote! { f64 },
            "Boolean" => quote::quote! { bool },
            "CustomPropertyValue" => quote::quote! { serde_json::Value },
            name if enums.contains_key(name) => {
                let ident = quote::format_ident!("{name}");
                quote::quote! { #ident }
            }
            // Boxed: input objects may contain themselves.
            name if inputs.contains_key(name) => {
                let ident = quote::format_ident!("{name}");
                quote::quote! { Box<#ident> }
            }
            _ => quote::quote! { String },
        },
    };
    if ty.nullable {
        quote::quote! { Option<#base> }
    } else {
        base
    }
}

fn read_permission_data<T: serde::de::DeserializeOwned>(file: &str) -> T {
    let path = Path::new(PERMISSIONS).join(file);
    serde_json::from_slice(
        &fs::read(&path).unwrap_or_else(|error| panic!("cannot read {}: {error}", path.display())),
    )
    .unwrap_or_else(|error| panic!("{} is malformed: {error}", path.display()))
}

/// `requirements(kind, operation_id)`: for each spec operation a token kind can call, the
/// permissions and access levels the GitHub Apps data lists for it.
fn permission_table(spec: &Value) -> String {
    let mut ids = BTreeMap::new();
    for (path, item) in spec["paths"].as_object().expect("the spec has paths") {
        for (verb, operation) in item.as_object().expect("a path item is an object") {
            if let Some(id) = operation.get("operationId").and_then(Value::as_str) {
                ids.insert((verb.clone(), path.clone()), id.to_owned());
            }
        }
    }
    let mut arms = String::new();
    for TokenKindData {
        variant: kind,
        enabled: enabled_file,
        permissions: permissions_file,
        applies,
    } in TOKEN_KINDS
    {
        let enabled: BTreeMap<String, Vec<DataOperation>> = read_permission_data(enabled_file);
        let permissions: BTreeMap<String, Permission> = read_permission_data(permissions_file);
        let mut required: BTreeMap<&str, BTreeSet<(&str, &str)>> = BTreeMap::new();
        for operation in enabled.values().flatten() {
            if let Some(id) = ids.get(&(operation.verb.clone(), operation.request_path.clone())) {
                required.entry(id).or_default();
            }
        }
        for (name, permission) in &permissions {
            for row in permission.permissions.iter().filter(|row| applies(row)) {
                let key = (
                    row.operation.verb.clone(),
                    row.operation.request_path.clone(),
                );
                if let Some(set) = ids.get(&key).and_then(|id| required.get_mut(id.as_str())) {
                    set.insert((name, &row.access));
                }
            }
        }
        for (id, set) in required {
            let requirements: Vec<String> = set
                .into_iter()
                .map(|(permission, access)| {
                    let access = match access {
                        "read" => "Read",
                        "write" => "Write",
                        "admin" => "Admin",
                        other => panic!("{permissions_file}: unknown access {other}"),
                    };
                    format!(
                        "Requirement {{ permission: {permission:?}, access: Access::{access} }}"
                    )
                })
                .collect();
            arms.push_str(&format!(
                "(TokenKind::{kind}, {id:?}) => Some(&[{}]),\n",
                requirements.join(", ")
            ));
        }
    }
    format!(
        "/// The permissions an operation needs from a `kind` token, any one of which suffices, or\n\
         /// `None` when that kind of token cannot call it.\n\
         pub fn requirements(kind: TokenKind, operation: &str) -> Option<&'static [Requirement]> {{\n\
         match (kind, operation) {{\n{arms}_ => None,\n}}\n}}\n"
    )
}

/// The Rust source of `MULTI_SEGMENT`: every `(path template, parameter)` the spec marks
/// `x-multi-segment`, whose value may span `/`, such as `ref` in `/repos/{owner}/{repo}/git/refs/{ref}`.
fn multi_segment_params(spec: &Value) -> String {
    let parameters = &spec["components"]["parameters"];
    let mut found = BTreeSet::new();
    for (path, item) in spec["paths"].as_object().expect("spec paths") {
        let operations = item.as_object().expect("spec path item");
        for parameter in operations
            .values()
            .filter_map(|operation| operation.get("parameters"))
            .flat_map(|list| list.as_array().expect("operation parameters"))
        {
            let parameter = match parameter["$ref"].as_str() {
                Some(reference) => {
                    let name = reference
                        .strip_prefix("#/components/parameters/")
                        .expect("parameter references point at components");
                    &parameters[name]
                }
                None => parameter,
            };
            let multi = parameter["x-multi-segment"].as_bool() == Some(true)
                || parameter["schema"]["x-multi-segment"].as_bool() == Some(true);
            if parameter["in"] == "path" && multi {
                let name = parameter["name"].as_str().expect("parameter name");
                found.insert((path.clone(), name.to_owned()));
            }
        }
    }
    let entries: String = found
        .iter()
        .map(|(path, name)| format!("    ({path:?}, {name:?}),\n"))
        .collect();
    format!(
        "/// `(path template, parameter)` pairs whose value may span `/`.\n\
         pub(crate) static MULTI_SEGMENT: &[(&str, &str)] = &[\n{entries}];\n"
    )
}

/// The schemas under `dir` as definitions of one document, keyed by [`definition_name`], with
/// their references rewritten to `#/definitions/<name>`, and the names of the event schemas
/// among them, whose `$id` is `<event>$<action>` rather than a path such as `common/user`.
fn read_webhook_definitions(dir: &Path) -> (BTreeMap<String, Value>, BTreeSet<String>) {
    let mut schemas = BTreeMap::new();
    let mut events = BTreeSet::new();
    let mut pending = vec![dir.to_owned()];
    while let Some(path) = pending.pop() {
        if path.is_dir() {
            for entry in fs::read_dir(&path).expect("cannot list the webhook schemas") {
                pending.push(entry.expect("cannot list the webhook schemas").path());
            }
        } else if path
            .extension()
            .is_some_and(|extension| extension == "json")
        {
            let mut schema: Value =
                serde_json::from_slice(&fs::read(&path).expect("cannot read a webhook schema"))
                    .unwrap_or_else(|error| panic!("{} is not JSON: {error}", path.display()));
            let object = schema
                .as_object_mut()
                .unwrap_or_else(|| panic!("{} is not a schema object", path.display()));
            object.remove("$schema");
            let id = object
                .remove("$id")
                .and_then(|id| id.as_str().map(str::to_owned))
                .unwrap_or_else(|| panic!("{} has no $id", path.display()));
            // References resolve against the `$id`, relative to the schemas directory.
            let base = id.rsplit_once('/').map_or("", |(base, _)| base);
            rewrite_references(&mut schema, base);
            if id.contains('$') {
                events.insert(definition_name(&id));
            }
            schemas.insert(definition_name(&id), schema);
        }
    }
    (schemas, events)
}

/// [`read_webhook_definitions`] for the pinned `spec/webhooks` tree, which must contain every
/// aggregate event in [`WEBHOOK_EVENTS`].
fn webhook_definitions(dir: &Path) -> (BTreeMap<String, Value>, BTreeSet<String>) {
    let (schemas, events) = read_webhook_definitions(dir);
    for event in WEBHOOK_EVENTS {
        assert!(
            schemas.contains_key(&format!("{event}-event")),
            "{WEBHOOK_SCHEMAS} has no schema for {event}"
        );
    }
    (schemas, events)
}

/// The `events` schemas and every schema they reference, with each per-action narrowing of a
/// shared schema collapsed to that schema (see [`collapse_narrowing`]).
fn webhook_type_definitions(
    schemas: &BTreeMap<String, Value>,
    events: &BTreeSet<String>,
) -> BTreeMap<String, Value> {
    let mut needed = BTreeSet::new();
    let mut pending: Vec<String> = events.iter().cloned().collect();
    while let Some(name) = pending.pop() {
        let schema = schemas
            .get(&name)
            .unwrap_or_else(|| panic!("{WEBHOOK_SCHEMAS} has no schema {name}"));
        if needed.insert(name) {
            referenced(schema, &mut pending);
        }
    }
    let mut definitions: BTreeMap<String, Value> = needed
        .into_iter()
        .map(|name| {
            let schema = schemas[&name].clone();
            (name, schema)
        })
        .collect();
    let mut narrowed_required = BTreeMap::new();
    for event in events {
        let schema = definitions.get_mut(event).expect("events are needed");
        collapse_narrowing(schema, schemas, &mut narrowed_required);
    }
    for (name, keys) in narrowed_required {
        let required = definitions
            .get_mut(&name)
            .expect("a narrowed schema is needed")
            .as_object_mut()
            .expect("a narrowed schema is an object")
            .entry("required")
            .or_insert_with(|| Value::Array(Vec::new()))
            .as_array_mut()
            .expect("required is an array");
        for key in keys {
            if !required.iter().any(|item| item == key.as_str()) {
                required.push(Value::from(key));
            }
        }
    }
    for (name, pointer, property) in WEBHOOK_ALWAYS_SENT {
        let object = definitions
            .get_mut(name)
            .and_then(|schema| schema.pointer_mut(pointer))
            .unwrap_or_else(|| panic!("{WEBHOOK_SCHEMAS} has no {name}{pointer}"));
        assert!(
            object["properties"].get(property).is_some(),
            "{name}{pointer} has no property {property}"
        );
        let required = object
            .as_object_mut()
            .expect("an object schema")
            .entry("required")
            .or_insert_with(|| Value::Array(Vec::new()))
            .as_array_mut()
            .expect("required is an array");
        if !required.iter().any(|item| item == property) {
            required.push(Value::from(property));
        }
    }
    for (name, schema) in &mut definitions {
        integer_numbers(schema);
        if name == "committer" {
            // Git signatures keep their author's UTC offset, which `DateTime<Utc>` drops.
            schema["properties"]["date"]
                .as_object_mut()
                .expect("a committer has a date")
                .remove("format");
        }
    }
    definitions
}

/// Replaces each top-level property of the event `schema` that is an `allOf` of one shared
/// schema and parts that only narrow its properties, such as `pull_request` in
/// `pull_request/opened` (the shared pull request with `state` `open`), by the shared schema.
/// Every action of an event then carries the same Rust type for the object, and `validate`
/// checks the narrowing at delivery. Properties a narrowing requires are added to
/// `narrowed_required` under the shared schema's name, so the shared type always carries them.
fn collapse_narrowing(
    schema: &mut Value,
    schemas: &BTreeMap<String, Value>,
    narrowed_required: &mut BTreeMap<String, BTreeSet<String>>,
) {
    let Some(properties) = schema.get_mut("properties").and_then(Value::as_object_mut) else {
        return;
    };
    for property in properties.values_mut() {
        let Some(Value::Array(parts)) = property.get("allOf") else {
            continue;
        };
        let references: Vec<&Value> = parts
            .iter()
            .filter(|part| part.get("$ref").is_some())
            .collect();
        let [reference] = references[..] else {
            continue;
        };
        let name = reference["$ref"]
            .as_str()
            .and_then(|target| target.strip_prefix("#/definitions/"))
            .expect("references point at definitions")
            .to_owned();
        let target = schemas[&name]
            .get("properties")
            .and_then(Value::as_object)
            .expect("an allOf references an object schema");
        for part in parts.iter().filter(|part| part.get("$ref").is_none()) {
            let narrows = part
                .get("properties")
                .and_then(Value::as_object)
                .is_none_or(|properties| properties.keys().all(|key| target.contains_key(key)));
            assert!(narrows, "an allOf adds properties to {name}");
            let required = part
                .get("required")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
                .map(str::to_owned);
            narrowed_required
                .entry(name.clone())
                .or_default()
                .extend(required);
        }
        *property = reference.clone();
    }
}

/// Names the schema `push$event` `push-event` and `common/commit.schema.json` `commit`.
fn definition_name(id: &str) -> String {
    let file = id.rsplit('/').next().unwrap_or(id);
    file.strip_suffix(".schema.json")
        .unwrap_or(file)
        .replace('$', "-")
}

/// Rewrites every reference inside `value` to another schema file, relative to `base`, as a
/// reference to its definition.
fn rewrite_references(value: &mut Value, base: &str) {
    match value {
        Value::Array(items) => items
            .iter_mut()
            .for_each(|item| rewrite_references(item, base)),
        Value::Object(object) => {
            if let Some(Value::String(reference)) = object.get_mut("$ref") {
                assert!(
                    !reference.contains('#'),
                    "reference {reference} has a fragment"
                );
                let mut segments: Vec<&str> = base.split('/').filter(|s| !s.is_empty()).collect();
                for segment in reference.split('/') {
                    match segment {
                        ".." => {
                            segments.pop();
                        }
                        "." => {}
                        segment => segments.push(segment),
                    }
                }
                *reference = format!("#/definitions/{}", definition_name(&segments.join("/")));
            }
            object
                .values_mut()
                .for_each(|item| rewrite_references(item, base));
        }
        _ => {}
    }
}

/// Generates serde types for the webhook payload `definitions`.
fn webhook_types(mut definitions: BTreeMap<String, Value>) -> TokenStream {
    // Without `additionalProperties: false` typify generates types that ignore unknown fields,
    // so converting a response type to a payload type drops what the payload does not carry.
    // `validate` still rejects payloads with extra fields.
    definitions
        .values_mut()
        .for_each(allow_additional_properties);
    let definitions: Vec<(String, Schema)> = definitions
        .into_iter()
        .map(|(name, schema)| {
            let schema: schemars::schema::Schema =
                serde_json::from_value(schema).unwrap_or_else(|error| {
                    panic!("webhook schema {name} is not JSON Schema: {error}")
                });
            (name, schema)
        })
        .collect();
    let settings = jiff_settings(definitions.iter().map(|(_, schema)| schema));
    let mut space = typify::TypeSpace::new(&settings);
    space
        .add_ref_types(definitions)
        .expect("typify cannot convert the webhook schemas");
    let types = space.to_stream();
    // The schemas describe variants and fields the fake never sends.
    quote::quote! {
        #[allow(dead_code)]
        mod generated {
            #types
        }
        pub use generated::*;
    }
}

/// Types `number` properties as integers. octokit/webhooks types some ids, such as a workflow
/// job's `run_id`, as `number`; its `workflow_job/queued.payload.json` example sends an integer.
fn integer_numbers(value: &mut Value) {
    match value {
        Value::Array(items) => items.iter_mut().for_each(integer_numbers),
        Value::Object(object) => {
            if object.get("type") == Some(&Value::from("number")) {
                object.insert("type".to_owned(), Value::from("integer"));
            }
            object.values_mut().for_each(integer_numbers);
        }
        _ => {}
    }
}

/// Removes `additionalProperties: false` from `value` and every schema inside it.
fn allow_additional_properties(value: &mut Value) {
    match value {
        Value::Array(items) => items.iter_mut().for_each(allow_additional_properties),
        Value::Object(object) => {
            if object.get("additionalProperties") == Some(&Value::Bool(false)) {
                object.remove("additionalProperties");
            }
            object.values_mut().for_each(allow_additional_properties);
        }
        _ => {}
    }
}

/// Applies `overrides` to the component schemas of `spec`.
fn apply_overrides(spec: &mut Value, overrides: Vec<Override>) {
    for patch in overrides {
        let pointer = format!("/components/schemas/{}{}", patch.schema, patch.path);
        let object = spec
            .pointer_mut(&pointer)
            .and_then(Value::as_object_mut)
            .unwrap_or_else(|| panic!("override target {pointer} is not a schema object"));
        let properties = object
            .entry("properties")
            .or_insert_with(|| json!({}))
            .as_object_mut()
            .unwrap_or_else(|| panic!("{pointer}/properties is not an object"));
        for (name, schema) in patch.properties {
            assert!(
                properties.insert(name.clone(), schema).is_none(),
                "override adds {name} to {pointer}, which already has it"
            );
        }
        for name in &patch.required {
            assert!(
                properties.contains_key(name),
                "override requires {name}, which {pointer} does not define"
            );
        }
        let required = object
            .entry("required")
            .or_insert_with(|| json!([]))
            .as_array_mut()
            .unwrap_or_else(|| panic!("{pointer}/required is not an array"));
        for name in patch.required {
            if !required.contains(&Value::String(name.clone())) {
                required.push(name.into());
            }
        }
    }
}

/// Generates typed models for supported responses and JSON request bodies.
fn api_types(spec: &Value) -> TokenStream {
    let mut schemas: BTreeMap<String, Value> = spec["components"]["schemas"]
        .as_object()
        .expect("the spec has no component schemas")
        .iter()
        .map(|(name, schema)| (name.clone(), schema.clone()))
        .collect();
    // A repository ruleset's conditions are `repository-ruleset-conditions`; the anyOf with the
    // organization conditions makes typify generate a second type of the same name.
    schemas.get_mut("repository-ruleset").unwrap()["properties"]["conditions"] =
        json!({ "$ref": "#/components/schemas/repository-ruleset-conditions" });
    let paths = spec["paths"].as_object().expect("the spec has no paths");
    let mut roots: Vec<String> = RESPONSE_SCHEMAS
        .iter()
        .map(|name| (*name).to_owned())
        .collect();
    let mut request_fields = BTreeMap::new();
    let mut nullable_bodies = Vec::new();
    for operation_id in REQUEST_OPERATIONS {
        let (method, operation) = paths
            .values()
            .filter_map(Value::as_object)
            .flat_map(|methods| methods.iter())
            .find(|(_, operation)| operation["operationId"] == operation_id)
            .unwrap_or_else(|| panic!("the spec has no operation {operation_id}"));
        let schema = operation["requestBody"]["content"]["application/json"]["schema"]
            .as_object()
            .unwrap_or_else(|| panic!("operation {operation_id} has no JSON body schema"));
        let name = request_type_name(operation_id);
        let body_nullable = schema.get("nullable") == Some(&Value::Bool(true));
        let schema_name = if body_nullable {
            format!("{name}Body")
        } else {
            name.clone()
        };
        let mut schema = Value::Object(schema.clone());
        schema.as_object_mut().unwrap().remove("nullable");
        if operation_id == "pulls/request-reviewers"
            && let Some(object) = schema.as_object_mut()
        {
            // The schema's anyOf permits either property but not both, while GitHub accepts both.
            // Keep both optional in the model and enforce at least one in the handler.
            object.remove("anyOf");
        }
        if matches!(operation_id, "checks/create" | "checks/update")
            && let Some(object) = schema.as_object_mut()
        {
            // The oneOf/anyOf only constrains `status` against `conclusion`. The request
            // validator still enforces it; the model keeps every property optional.
            object.remove("oneOf");
            object.remove("anyOf");
            object.remove("discriminator");
        }
        if operation_id == "repos/update-webhook" {
            let config_name = "ReposUpdateWebhookRequestConfig";
            let mut config = spec["components"]["schemas"]["webhook-config"].clone();
            config["properties"]["secret"]["nullable"] = Value::Bool(true);
            schemas.insert(config_name.to_owned(), config.clone());
            roots.push(config_name.to_owned());
            request_fields.insert(
                config_name.to_owned(),
                RequestFields::from_schema(&config, false),
            );
            schema["properties"]["config"] = json!({
                "$ref": format!("#/components/schemas/{config_name}")
            });
        }
        // Updating a ruleset keeps the properties the PUT omits, as a PATCH does.
        let partial =
            method.eq_ignore_ascii_case("patch") || operation_id == "repos/update-repo-ruleset";
        let mut request_rules = RequestFields::from_schema(&schema, partial);
        if operation_id == "repos/update" {
            request_rules
                .nullable
                .extend(["description".to_owned(), "homepage".to_owned()]);
        }
        request_fields.insert(schema_name.clone(), request_rules);
        if operation_id == "git/create-tree" {
            // `tree[].sha` is nullable so a JSON `null` deletes the path from `base_tree`.
            request_fields.insert(
                "GitCreateTreeRequestTreeItem".to_owned(),
                RequestFields {
                    required: BTreeSet::new(),
                    nullable: ["sha".to_owned()].into_iter().collect(),
                    patch: false,
                },
            );
        }
        schemas.insert(schema_name.clone(), schema);
        roots.push(schema_name.clone());
        if body_nullable {
            nullable_bodies.push((name, schema_name));
        }
    }

    for operation_id in RESPONSE_OPERATIONS {
        let operation = paths
            .values()
            .filter_map(Value::as_object)
            .flat_map(|methods| methods.values())
            .find(|operation| operation["operationId"] == operation_id)
            .unwrap_or_else(|| panic!("the spec has no operation {operation_id}"));
        let responses = operation["responses"]
            .as_object()
            .expect("operation responses are an object");
        let schema = responses
            .iter()
            .filter(|(status, _)| status.starts_with('2'))
            .find_map(|(_, response)| response["content"]["application/json"]["schema"].as_object())
            .unwrap_or_else(|| panic!("operation {operation_id} has no JSON success schema"));
        let name = response_type_name(operation_id);
        schemas.insert(name.clone(), Value::Object(schema.clone()));
        roots.push(name.clone());
    }

    let mut generated = generate_types(schemas, roots, request_fields);
    for (name, inner) in nullable_bodies {
        generated.extend(
            TokenStream::from_str(&format!("pub type {name} = Option<{inner}>;"))
                .expect("nullable body alias is valid Rust"),
        );
    }
    generated
}

/// The field presence rules for one request object schema.
#[derive(Default)]
struct RequestFields {
    /// Properties that the pinned schema requires.
    required: BTreeSet<String>,
    /// Optional properties that accept an explicit `null` separately from omission.
    nullable: BTreeSet<String>,
    /// Whether omission means no update rather than applying schema defaults.
    patch: bool,
}

impl RequestFields {
    /// Reads required and nullable properties from an operation's body schema.
    fn from_schema(schema: &Value, patch: bool) -> Self {
        let required = schema["required"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .map(str::to_owned)
            .collect();
        let nullable = schema["properties"]
            .as_object()
            .into_iter()
            .flat_map(|properties| properties.iter())
            .filter(|(_, property)| property["nullable"] == true)
            .map(|(name, _)| name.clone())
            .collect();
        Self {
            required,
            nullable,
            patch,
        }
    }
}

/// Names the generated request type for an OpenAPI operation ID.
fn request_type_name(operation_id: &str) -> String {
    let name = operation_id
        .split(|character: char| !character.is_ascii_alphanumeric())
        .filter(|part| !part.is_empty())
        .map(|part| {
            let mut characters = part.chars();
            characters
                .next()
                .map(|first| first.to_ascii_uppercase().to_string() + characters.as_str())
                .unwrap_or_default()
        })
        .collect::<String>();
    format!("{name}Request")
}

/// Names the generated response type for an OpenAPI operation ID.
fn response_type_name(operation_id: &str) -> String {
    let request_name = request_type_name(operation_id);
    format!("{}Response", request_name.trim_end_matches("Request"))
}

/// Generates the schemas reachable from `roots` with typify.
fn generate_types(
    mut schemas: BTreeMap<String, Value>,
    roots: Vec<String>,
    request_fields: BTreeMap<String, RequestFields>,
) -> TokenStream {
    // OpenAPI 3.0's `nullable` is not JSON Schema. A nullable component becomes non-null and
    // every reference to it nullable, so the named type and its nullable uses stay distinct.
    let nullable: BTreeSet<String> = schemas
        .iter_mut()
        .filter(|(_, schema)| {
            schema.as_object().and_then(|object| object.get("nullable")) == Some(&Value::Bool(true))
        })
        .map(|(name, schema)| {
            schema.as_object_mut().unwrap().remove("nullable");
            name.clone()
        })
        .collect();
    for schema in schemas.values_mut() {
        rewrite_nullable(schema, &nullable);
    }

    let mut needed = BTreeSet::new();
    let mut pending = roots;
    while let Some(name) = pending.pop() {
        let schema = schemas
            .get(&name)
            .unwrap_or_else(|| panic!("the spec has no schema {name}"));
        if needed.insert(name) {
            referenced(schema, &mut pending);
        }
    }
    let definitions: Vec<(String, Schema)> = needed
        .into_iter()
        .map(|name| {
            let schema: schemars::schema::Schema = serde_json::from_value(schemas[&name].clone())
                .unwrap_or_else(|error| panic!("schema {name} is not JSON Schema: {error}"));
            (name, schema)
        })
        .collect();
    let settings = jiff_settings(definitions.iter().map(|(_, schema)| schema));
    let mut space = typify::TypeSpace::new(&settings);
    space
        .add_ref_types(definitions)
        .unwrap_or_else(|error| panic!("typify cannot convert the API schemas: {error}"));
    let mut file =
        syn::parse2::<syn::File>(space.to_stream()).expect("typify generated invalid API models");
    let mut changed_fields = BTreeMap::<String, BTreeSet<String>>::new();
    for item in &mut file.items {
        let syn::Item::Struct(item) = item else {
            continue;
        };
        let Some(fields) = request_fields.get(&item.ident.to_string()) else {
            continue;
        };
        let syn::Fields::Named(named) = &mut item.fields else {
            continue;
        };
        for field in &mut named.named {
            let Some(ident) = &field.ident else {
                continue;
            };
            let name = wire_field_name(field).unwrap_or_else(|| ident.to_string());
            if fields.required.contains(&name) {
                continue;
            }
            let optional = option_inner(&field.ty);
            let nullable = fields.nullable.contains(&name);
            if optional.is_none() && !fields.patch && !nullable {
                continue;
            }
            let inner = optional.unwrap_or_else(|| field.ty.clone());
            if fields.patch {
                remove_serde_default(&mut field.attrs);
                changed_fields
                    .entry(item.ident.to_string())
                    .or_default()
                    .insert(name.clone());
            }
            if nullable {
                remove_serde_skip_serializing_if(&mut field.attrs);
                field.ty = syn::parse_quote!(Option<Option<#inner>>);
                field.attrs.push(syn::parse_quote!(
                    #[serde(default, skip_serializing_if = "Option::is_none", deserialize_with = "crate::types::deserialize_nullable_optional")]
                ));
            } else if fields.patch {
                remove_serde_skip_serializing_if(&mut field.attrs);
                field.ty = syn::parse_quote!(Option<#inner>);
                field.attrs.push(syn::parse_quote!(
                    #[serde(default, skip_serializing_if = "Option::is_none", deserialize_with = "crate::types::deserialize_optional")]
                ));
            } else {
                field.attrs.push(syn::parse_quote!(
                    #[serde(default, deserialize_with = "crate::types::deserialize_optional")]
                ));
            }
        }
    }
    wrap_patch_default_values(&mut file.items, changed_fields);
    TokenStream::from_str(&prettyplease::unparse(&file))
        .expect("prettyplease output was not valid Rust tokens")
}

/// Reads a generated field's serialized name, such as `type` for the Rust identifier `type_`.
fn wire_field_name(field: &syn::Field) -> Option<String> {
    field.attrs.iter().find_map(|attribute| {
        if !attribute.path().is_ident("serde") {
            return None;
        }
        let syn::Meta::List(list) = &attribute.meta else {
            return None;
        };
        let metas = list
            .parse_args_with(
                syn::punctuated::Punctuated::<syn::Meta, syn::Token![,]>::parse_terminated,
            )
            .ok()?;
        metas.into_iter().find_map(|meta| {
            let syn::Meta::NameValue(value) = meta else {
                return None;
            };
            if !value.path.is_ident("rename") {
                return None;
            }
            let syn::Expr::Lit(expression) = value.value else {
                return None;
            };
            let syn::Lit::Str(name) = expression.lit else {
                return None;
            };
            Some(name.value())
        })
    })
}

/// Keeps generated `Default` implementations valid after PATCH fields become optional.
fn wrap_patch_default_values(
    items: &mut [syn::Item],
    changed_fields: BTreeMap<String, BTreeSet<String>>,
) {
    for item in items {
        let syn::Item::Impl(implementation) = item else {
            continue;
        };
        let Some((_, trait_path, _)) = &implementation.trait_ else {
            continue;
        };
        if trait_path
            .segments
            .last()
            .is_none_or(|segment| segment.ident != "Default")
        {
            continue;
        }
        let syn::Type::Path(self_type) = implementation.self_ty.as_ref() else {
            continue;
        };
        let Some(fields) = self_type
            .path
            .segments
            .last()
            .and_then(|segment| changed_fields.get(&segment.ident.to_string()))
        else {
            continue;
        };
        for member in implementation.items.iter_mut() {
            let syn::ImplItem::Fn(method) = member else {
                continue;
            };
            if method.sig.ident != "default" {
                continue;
            }
            for statement in &mut method.block.stmts {
                let syn::Stmt::Expr(syn::Expr::Struct(structure), _) = statement else {
                    continue;
                };
                for field in &mut structure.fields {
                    let syn::Member::Named(name) = &field.member else {
                        continue;
                    };
                    if fields.contains(&name.to_string()) {
                        let value = field.expr.clone();
                        let is_default = matches!(
                            &value,
                            syn::Expr::Call(call)
                                if matches!(call.func.as_ref(), syn::Expr::Path(path)
                                    if path.path.segments.last().is_some_and(|segment| segment.ident == "default"))
                        );
                        if !is_default {
                            field.expr = syn::parse_quote!(Some(#value));
                        }
                    }
                }
            }
        }
    }
}

/// Removes typify's `Vec::is_empty` serializer when a PATCH vector becomes optional.
fn remove_serde_skip_serializing_if(attributes: &mut [syn::Attribute]) {
    for attribute in attributes.iter_mut() {
        if !attribute.path().is_ident("serde") {
            continue;
        }
        let syn::Meta::List(list) = &mut attribute.meta else {
            continue;
        };
        let metas = list
            .parse_args_with(
                syn::punctuated::Punctuated::<syn::Meta, syn::Token![,]>::parse_terminated,
            )
            .expect("generated serde attributes parse");
        let metas = metas
            .into_iter()
            .filter(|meta| !meta.path().is_ident("skip_serializing_if"))
            .collect::<syn::punctuated::Punctuated<_, syn::Token![,]>>();
        list.tokens = metas.into_token_stream();
    }
}

/// Removes a schema default from a PATCH field, where omission means “leave unchanged”.
fn remove_serde_default(attributes: &mut [syn::Attribute]) {
    for attribute in attributes.iter_mut() {
        if !attribute.path().is_ident("serde") {
            continue;
        }
        let syn::Meta::List(list) = &mut attribute.meta else {
            continue;
        };
        let mut metas = list
            .parse_args_with(
                syn::punctuated::Punctuated::<syn::Meta, syn::Token![,]>::parse_terminated,
            )
            .expect("generated serde attributes parse");
        metas = metas
            .into_iter()
            .filter(|meta| !meta.path().is_ident("default"))
            .collect();
        list.tokens = metas.into_token_stream();
    }
}

/// Returns the inner type of an `Option<T>` field.
fn option_inner(ty: &syn::Type) -> Option<syn::Type> {
    let syn::Type::Path(path) = ty else {
        return None;
    };
    let segment = path.path.segments.last()?;
    if segment.ident != "Option" {
        return None;
    }
    let syn::PathArguments::AngleBracketed(arguments) = &segment.arguments else {
        return None;
    };
    match arguments.args.first()? {
        syn::GenericArgument::Type(inner) => Some(inner.clone()),
        _ => None,
    }
}

/// Maps every JSON Schema `date-time` string to Jiff's timestamp type.
fn jiff_settings<'a>(schemas: impl IntoIterator<Item = &'a Schema>) -> TypeSpaceSettings {
    fn visit(value: &Value, settings: &mut TypeSpaceSettings) {
        match value {
            Value::Object(object) => {
                let is_string = object.get("type").is_some_and(|kind| {
                    kind.as_str() == Some("string")
                        || kind.as_array().is_some_and(|kinds| {
                            kinds.iter().any(|kind| kind.as_str() == Some("string"))
                        })
                });
                if is_string && object.get("format").and_then(Value::as_str) == Some("date-time") {
                    let mut schema = value.clone();
                    schema["type"] = Value::String("string".to_owned());
                    let schema: Schema = serde_json::from_value(schema)
                        .expect("date-time schema is valid JSON Schema");
                    let Schema::Object(schema) = schema else {
                        unreachable!("a date-time schema is an object");
                    };
                    settings.with_conversion(
                        schema,
                        "::jiff::Timestamp",
                        [TypeSpaceImpl::Display, TypeSpaceImpl::FromStr].into_iter(),
                    );
                }
                object.values().for_each(|value| visit(value, settings));
            }
            Value::Array(values) => values.iter().for_each(|value| visit(value, settings)),
            _ => {}
        }
    }

    let mut settings = TypeSpaceSettings::default();
    for schema in schemas {
        let value = serde_json::to_value(schema).expect("schema is serializable");
        visit(&value, &mut settings);
    }
    settings
}

/// Rewrites `nullable: true` as `anyOf` with `null`, and references to `nullable` components
/// likewise.
fn rewrite_nullable(value: &mut Value, nullable: &BTreeSet<String>) {
    match value {
        Value::Array(items) => items
            .iter_mut()
            .for_each(|item| rewrite_nullable(item, nullable)),
        Value::Object(object) => {
            let reference = object.get("$ref").and_then(Value::as_str);
            let nullable_reference = reference.is_some_and(|reference| {
                nullable.contains(reference.rsplit('/').next().unwrap_or(reference))
            });
            if !nullable_reference {
                object
                    .values_mut()
                    .for_each(|item| rewrite_nullable(item, nullable));
            }
            if nullable_reference || object.remove("nullable") == Some(Value::Bool(true)) {
                let inner = Value::Object(std::mem::take(object));
                object.insert("anyOf".to_owned(), json!([inner, { "type": "null" }]));
            }
        }
        _ => {}
    }
}

/// Collects the names of the components `value` references.
fn referenced(value: &Value, names: &mut Vec<String>) {
    match value {
        Value::Array(items) => items.iter().for_each(|item| referenced(item, names)),
        Value::Object(object) => {
            if let Some(reference) = object.get("$ref").and_then(Value::as_str) {
                names.push(reference.rsplit('/').next().unwrap_or(reference).to_owned());
            }
            object.values().for_each(|item| referenced(item, names));
        }
        _ => {}
    }
}
