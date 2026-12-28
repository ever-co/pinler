// SPDX-License-Identifier: Apache-2.0
//! Ghost as a place to publish articles, stored as `ghost`.
//!
//! It speaks the Admin API of the site with the key of a custom integration. The key itself never leaves Pinler: each
//! request carries a token signed with its secret half, good for five minutes. An article is a post with the finished
//! HTML, video players included. Ghost shows a cover from the address it has.
//!
//! Each change names the edit it follows, and Ghost refuses it when somebody edited the post since it was read.

mod key;
mod site;

use std::sync::Arc;

use ever_pinler_cms_wire::{private_hosts, verified};
use ever_pinler_core::async_trait;
use ever_pinler_core::capability::{Capability, HostRule};
use ever_pinler_core::contract::{Answer, Call, Nothing};
use ever_pinler_core::name::PluginId;
use ever_pinler_plugin_api::Version;
use ever_pinler_plugin_api::host::HostHandle;
use ever_pinler_plugin_api::manifest::Manifest;
use ever_pinler_plugin_api::plugin::{Plugin, Registrar, Verified};
use ever_pinler_plugin_api::settings::{CredentialField, CredentialsSchema};
use ever_pinler_publish_target_api::{
    About, Account, CALL_SECONDS, Change, Cms, NewPost, PostId, PublishTarget, SITE_FIELD,
    SavedPost, SignIn, Slug, TakeBack, TakenBack, Updated, VideoForm,
};
use time::Duration;

pub use crate::key::is_admin_key;
use crate::site::GhostSite;

/// The id of the plugin.
pub const PLUGIN_ID: PluginId = PluginId::from_static("ever.cms.ghost");
/// The id its connections are stored under, as before.
pub const STORED_ID: &str = "ghost";
/// The field of the key.
pub const KEY_FIELD: &str = "key";

const CMS: Cms<'static> = Cms("Ghost");
const SIGN_IN: &str =
    "Paste the Admin API key of a Ghost custom integration: two parts joined by a colon.";

/// The plugin.
#[derive(Debug, Clone, Copy, Default)]
pub struct Ghost;

#[async_trait]
impl Plugin for Ghost {
    fn manifest(&self) -> Manifest {
        let hosts = vec![HostRule::InSetting(SITE_FIELD.to_owned())];
        Manifest::plugin(
            PLUGIN_ID,
            CMS.0,
            "Puts articles on a Ghost site and keeps them current, with the key of a custom integration.",
            Version::new(0, 1, 0),
        )
        .stored_as(STORED_ID)
        .provides::<dyn PublishTarget>()
        .credentials(CredentialsSchema::new(vec![
            CredentialField::plain(SITE_FIELD, "Site address"),
            CredentialField::secret(KEY_FIELD, "Admin API key"),
        ]))
        .env(private_hosts())
        .capability(Capability::Http(hosts))
        .capability(Capability::Secrets(vec![KEY_FIELD.to_owned()]))
    }

    fn register(&self, registrar: &mut Registrar) {
        registrar.provide::<dyn PublishTarget>(|host| Ok(Arc::new(GhostTarget(host))));
    }

    /// Asks the site for its title and its posts with the key.
    async fn verify(&self, host: HostHandle) -> Answer<Verified> {
        let deadline = host.now() + Duration::seconds(CALL_SECONDS.cast_signed());
        let checked = async {
            let target = GhostSite::new(&host)?;
            let account = target.check(deadline).await?;
            Ok(account.verdict(target.site.address()))
        };
        verified(checked.await)
    }
}

/// The site of one account. The account is read at each call, so [`PublishTarget::about`] works without one.
struct GhostTarget(HostHandle);

impl GhostTarget {
    fn site(&self) -> Answer<GhostSite> {
        GhostSite::new(&self.0)
    }
}

#[async_trait]
impl PublishTarget for GhostTarget {
    async fn about(&self, _: &Call, _: Nothing) -> Answer<About> {
        Ok(About {
            name: CMS.0.to_owned(),
            videos: VideoForm::Player,
            sign_in: SIGN_IN.to_owned(),
        })
    }

    async fn sign_in(&self, _: &Call, _: Nothing) -> Answer<SignIn> {
        self.site().map(|_| SignIn::default())
    }

    async fn check(&self, call: &Call, _: Nothing) -> Answer<Account> {
        self.site()?.check(call.deadline).await
    }

    async fn find_by_slug(&self, call: &Call, asked: Slug) -> Answer<Option<SavedPost>> {
        self.site()?.find(call.deadline, &asked.slug).await
    }

    async fn find_by_id(&self, call: &Call, asked: PostId) -> Answer<Option<SavedPost>> {
        let found = self.site()?.post(call.deadline, &asked.id).await?;
        Ok(found.map(|found| found.post))
    }

    async fn create(&self, call: &Call, new: NewPost) -> Answer<SavedPost> {
        self.site()?.create(call.deadline, &new).await
    }

    async fn update(&self, call: &Call, change: Change) -> Answer<Updated> {
        self.site()?.update(call.deadline, change).await
    }

    async fn draft(&self, call: &Call, asked: TakeBack) -> Answer<TakenBack> {
        self.site()?.draft(call.deadline, &asked).await
    }
}
