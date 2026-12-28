// SPDX-License-Identifier: Apache-2.0
//! WordPress as a place to publish articles, stored as `wordpress`.
//!
//! It speaks the REST API of the site, signed in with an application password a person made for Pinler. An article is a
//! post with the finished HTML. A video stands in it as its address, and the site makes the player. The site keeps its
//! own copy of a cover, once, under a name that comes from the address of the picture.
//!
//! WordPress runs a name in square brackets as a shortcode of one of its plugins. An article that quotes one shows it, so
//! every opening bracket of an article is sent as an entity. A reader sees the same sign.
//!
//! WordPress takes any change of a post and guards none. So a post is read before it is written, and an edit somebody
//! makes in the seconds between the two is lost.

mod cover;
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

use crate::site::WordPressSite;

/// The id of the plugin.
pub const PLUGIN_ID: PluginId = PluginId::from_static("ever.cms.wordpress");
/// The id its connections are stored under, as before.
pub const STORED_ID: &str = "wordpress";
/// The field of the user name.
pub const USER_FIELD: &str = "user";
/// The field of the application password.
pub const PASSWORD_FIELD: &str = "password";

const CMS: Cms<'static> = Cms("WordPress");
const SIGN_IN: &str = "Enter the WordPress user name and an application password made for Pinler.";

/// The plugin.
#[derive(Debug, Clone, Copy, Default)]
pub struct WordPress;

#[async_trait]
impl Plugin for WordPress {
    fn manifest(&self) -> Manifest {
        // A cover is a picture on any site. It is read without the sign-in.
        let hosts = vec![
            HostRule::InSetting(SITE_FIELD.to_owned()),
            HostRule::ProjectSite,
        ];
        Manifest::plugin(
            PLUGIN_ID,
            CMS.0,
            "Puts articles on a WordPress site and keeps them current, with an application password.",
            Version::new(0, 1, 0),
        )
        .stored_as(STORED_ID)
        .provides::<dyn PublishTarget>()
        .credentials(CredentialsSchema::new(vec![
            CredentialField::plain(SITE_FIELD, "Site address"),
            CredentialField::plain(USER_FIELD, "User name"),
            CredentialField::secret(PASSWORD_FIELD, "Application password"),
        ]))
        .env(private_hosts())
        .capability(Capability::Http(hosts))
        .capability(Capability::Secrets(vec![PASSWORD_FIELD.to_owned()]))
    }

    fn register(&self, registrar: &mut Registrar) {
        registrar.provide::<dyn PublishTarget>(|host| Ok(Arc::new(WordPressTarget(host))));
    }

    /// Asks the site whose the account is and whether it can publish.
    async fn verify(&self, host: HostHandle) -> Answer<Verified> {
        let deadline = host.now() + Duration::seconds(CALL_SECONDS.cast_signed());
        let checked = async {
            let target = WordPressSite::new(&host)?;
            let account = target.check(deadline).await?;
            Ok(account.verdict(target.site.address()))
        };
        verified(checked.await)
    }
}

/// The site of one account. The account is read at each call, so [`PublishTarget::about`] works without one.
struct WordPressTarget(HostHandle);

impl WordPressTarget {
    fn site(&self) -> Answer<WordPressSite> {
        WordPressSite::new(&self.0)
    }
}

#[async_trait]
impl PublishTarget for WordPressTarget {
    async fn about(&self, _: &Call, _: Nothing) -> Answer<About> {
        Ok(About {
            name: CMS.0.to_owned(),
            videos: VideoForm::Address,
            sign_in: SIGN_IN.to_owned(),
        })
    }

    async fn sign_in(&self, _: &Call, _: Nothing) -> Answer<SignIn> {
        let login = Some(self.site()?.user().to_owned());
        Ok(SignIn { login })
    }

    async fn check(&self, call: &Call, _: Nothing) -> Answer<Account> {
        self.site()?.check(call.deadline).await
    }

    async fn find_by_slug(&self, call: &Call, asked: Slug) -> Answer<Option<SavedPost>> {
        self.site()?.find(call.deadline, &asked.slug).await
    }

    async fn find_by_id(&self, call: &Call, asked: PostId) -> Answer<Option<SavedPost>> {
        self.site()?.post(call.deadline, &asked.id).await
    }

    async fn create(&self, call: &Call, new: NewPost) -> Answer<SavedPost> {
        self.site()?.create(call.deadline, &new).await
    }

    async fn update(&self, call: &Call, change: Change) -> Answer<Updated> {
        self.site()?.update(call.deadline, &change).await
    }

    async fn draft(&self, call: &Call, asked: TakeBack) -> Answer<TakenBack> {
        self.site()?.draft(call.deadline, &asked).await
    }
}
