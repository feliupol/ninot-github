//! The `release` event.

#![expect(
    clippy::disallowed_types,
    clippy::disallowed_methods,
    reason = "untyped JSON; remove when this module is typed"
)]
#![cfg_attr(dylint_lib = "untyped_json", expect(untyped_json))]

use serde_json::{Map, Value};

use super::{Ctx, PayloadError, model};
use crate::types;
use crate::webhook_types as wt;

/// Queues `release` `action` for `release`.
///
/// `changes` is the edited `name` and `body` (`{"name": {"from": ...}}`). Other actions omit it.
pub(crate) fn deliver(
    ctx: &mut Ctx,
    action: &str,
    release: &types::Release,
    changes: Option<Map<String, Value>>,
) -> Result<(), PayloadError> {
    if !ctx.wants("release") {
        return Ok(());
    }
    let Some((repository, sender)) = ctx.parties("release", None)? else {
        return Ok(());
    };
    let mut release = match webhook_release(release) {
        Ok(release) => release,
        Err(error) => return ctx.enqueue_built("release", Err::<(), _>(error)),
    };
    if action == "unpublished" {
        // An unpublished release is a draft again.
        release.published_at = None;
    }
    macro_rules! payload {
        ($type:ident, $action:ident::$variant:ident) => {
            ctx.enqueue_built(
                "release",
                Ok(wt::$type {
                    action: wt::$action::$variant,
                    installation: None,
                    organization: None,
                    release,
                    repository,
                    sender,
                }),
            )
        };
    }
    match action {
        "created" => payload!(ReleaseCreated, ReleaseCreatedAction::Created),
        "deleted" => payload!(ReleaseDeleted, ReleaseDeletedAction::Deleted),
        "prereleased" => payload!(ReleasePrereleased, ReleasePrereleasedAction::Prereleased),
        "published" => payload!(ReleasePublished, ReleasePublishedAction::Published),
        "released" => payload!(ReleaseReleased, ReleaseReleasedAction::Released),
        "unpublished" => payload!(ReleaseUnpublished, ReleaseUnpublishedAction::Unpublished),
        "edited" => {
            let changes = Value::Object(changes.unwrap_or_default());
            let payload = serde_json::from_value(changes.clone())
                .map_err(|_| PayloadError::Unknown {
                    field: "changes",
                    value: changes.to_string(),
                })
                .map(|changes| wt::ReleaseEdited {
                    action: wt::ReleaseEditedAction::Edited,
                    changes,
                    installation: None,
                    organization: None,
                    release,
                    repository,
                    sender,
                });
            ctx.enqueue_built("release", payload)
        }
        other => ctx.enqueue_built(
            "release",
            Err::<(), _>(PayloadError::Unknown {
                field: "action",
                value: other.to_owned(),
            }),
        ),
    }
}

/// The webhook release for `release`, with an empty name and body when it has none.
fn webhook_release(release: &types::Release) -> Result<wt::Release, PayloadError> {
    Ok(wt::Release {
        assets: release.assets.iter().map(asset).collect::<Result<_, _>>()?,
        assets_url: release.assets_url.clone(),
        author: model::user(&release.author)?,
        body: release.body.clone().unwrap_or_default(),
        created_at: Some(release.created_at),
        discussion_url: release.discussion_url.clone(),
        draft: release.draft,
        html_url: release.html_url.clone(),
        id: release.id,
        mentions_count: release.mentions_count,
        name: release.name.clone().unwrap_or_default(),
        node_id: release.node_id.clone(),
        prerelease: release.prerelease,
        published_at: release.published_at,
        reactions: release
            .reactions
            .as_ref()
            .map(|rollup| model::reactions(Some(rollup), &release.url)),
        tag_name: release.tag_name.clone(),
        tarball_url: release.tarball_url.clone(),
        target_commitish: release.target_commitish.clone(),
        upload_url: release.upload_url.clone(),
        url: release.url.clone(),
        zipball_url: release.zipball_url.clone(),
    })
}

/// The webhook release asset for `asset`. The webhook schema only knows uploaded assets.
fn asset(asset: &types::ReleaseAsset) -> Result<wt::ReleaseAsset, PayloadError> {
    Ok(wt::ReleaseAsset {
        browser_download_url: asset.browser_download_url.clone(),
        content_type: asset.content_type.clone(),
        created_at: asset.created_at,
        download_count: asset.download_count,
        id: asset.id,
        label: asset.label.clone(),
        name: asset.name.clone(),
        node_id: asset.node_id.clone(),
        size: asset.size,
        state: wt::ReleaseAssetState::Uploaded,
        updated_at: asset.updated_at,
        uploader: asset
            .uploader
            .as_ref()
            .map(model::nullable_user)
            .transpose()?,
        url: asset.url.clone(),
    })
}

#[cfg(test)]
mod tests {
    use super::super::tests::{hooked_state, sole_payload};
    use super::*;
    use crate::render;

    /// A published release without assets.
    fn sample_release(author: types::SimpleUser) -> types::Release {
        let now = crate::time::now_utc();
        types::Release {
            assets: Vec::new(),
            assets_url: "https://api.github.com/repos/admin/tool/releases/1/assets".to_owned(),
            author,
            body: Some("notes".to_owned()),
            body_html: None,
            body_text: None,
            created_at: now,
            discussion_url: None,
            draft: false,
            html_url: "https://github.com/admin/tool/releases/tag/v1".to_owned(),
            id: 1,
            immutable: Some(false),
            mentions_count: None,
            name: Some("v1".to_owned()),
            node_id: "R_1".to_owned(),
            prerelease: false,
            published_at: Some(now),
            reactions: None,
            tag_name: "v1".to_owned(),
            tarball_url: Some("https://api.github.com/repos/admin/tool/tarball/v1".to_owned()),
            target_commitish: "main".to_owned(),
            updated_at: Some(now),
            upload_url:
                "https://uploads.github.com/repos/admin/tool/releases/1/assets{?name,label}"
                    .to_owned(),
            url: "https://api.github.com/repos/admin/tool/releases/1".to_owned(),
            zipball_url: Some("https://api.github.com/repos/admin/tool/zipball/v1".to_owned()),
        }
    }

    #[test]
    fn an_open_release_asset_is_delivered_uploaded() {
        let (mut state, request) = hooked_state();
        let author = render::simple_user(&request, state.account("admin").unwrap());
        let mut published = sample_release(author);
        let now = crate::time::now_utc();
        published.assets.push(types::ReleaseAsset {
            browser_download_url: "https://github.com/admin/tool/releases/download/v1/a.zip"
                .to_owned(),
            content_type: "application/zip".to_owned(),
            created_at: now,
            digest: None,
            download_count: 0,
            id: 1,
            label: None,
            name: "a.zip".to_owned(),
            node_id: "RA_1".to_owned(),
            size: 1,
            state: types::ReleaseAssetState::Open,
            updated_at: now,
            uploader: None,
            url: "https://api.github.com/repos/admin/tool/releases/assets/1".to_owned(),
        });
        deliver(
            &mut Ctx::new(&mut state, &request, "admin", "tool"),
            "published",
            &published,
            None,
        )
        .unwrap();
        assert_eq!(
            sole_payload(&state)["release"]["assets"][0]["state"],
            "uploaded"
        );
    }
}
