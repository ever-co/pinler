// SPDX-License-Identifier: Apache-2.0
//! Mails through a workspace's own account at Resend, over its HTTP interface.
//!
//! An account is one key. With the signing secret of a webhook it also takes the reports of the service.
//!
//! Resend knows our key again for 24 hours and answers a repeated call with the mail it made for the first one, so a mail
//! whose answer was lost is sent once more with the same key and stays one mail. It cannot look a mail up by our key.
//!
//! It writes its own `Message-ID`. The plugin reads it back after each mail, because answers name it. A key that may only
//! send cannot read it: then our own number is named, and the check of the account says so.
//!
//! What its public pages leave open, and what the plugin does until a real account has shown it:
//!
//! - which states a domain has beside `verified`. Every other one counts as not verified.
//! - whether the number of a mail is there as soon as the mail is taken. When it is not, ours is named.

mod domains;
mod refusals;
mod reports;
mod sender;
mod wire;

use std::sync::Arc;

use ever_pinler_core::async_trait;
use ever_pinler_core::capability::{Capability, HostRule};
use ever_pinler_core::contract::{Answer, CallError};
use ever_pinler_core::name::PluginId;
use ever_pinler_mail_sender_api::MailSender;
use ever_pinler_mail_service::filled;
use ever_pinler_plugin_api::Version;
use ever_pinler_plugin_api::host::HostHandle;
use ever_pinler_plugin_api::manifest::Manifest;
use ever_pinler_plugin_api::plugin::{Plugin, Registrar, Verified};
use ever_pinler_plugin_api::settings::{CredentialField, CredentialsSchema};

pub use self::reports::{REPORTS, WINDOW_MINUTES};
pub use self::sender::{LARGEST_MAIL, MOST_A_SECOND, ResendSender, SAFE_HOURS};

/// The id of the plugin.
pub const PLUGIN_ID: PluginId = PluginId::from_static("ever.mail-sender.resend");

/// The one host it calls.
pub const HOST: &str = "api.resend.com";

/// The names of the fields of an account.
pub mod fields {
    /// The key of the account.
    pub const API_KEY: &str = "apiKey";
    /// The signing secret of the webhook that sends the reports.
    pub const SIGNING_SECRET: &str = "signingSecret";
}

/// What a person reads who copied something else as the signing secret.
const NO_SIGNING_SECRET: &str =
    "The signing secret begins with whsec_. Copy it from the page of the webhook at Resend.";

/// The plugin.
#[derive(Debug, Clone, Copy, Default)]
pub struct Resend;

#[async_trait]
impl Plugin for Resend {
    fn manifest(&self) -> Manifest {
        let summary = "Sends your e-mails through your own account at Resend.";
        let secrets = [fields::API_KEY, fields::SIGNING_SECRET];
        Manifest::plugin(PLUGIN_ID, "Resend", summary, Version::new(0, 1, 0))
            .provides::<dyn MailSender>()
            .credentials(credentials())
            .capability(Capability::Http(vec![HostRule::Named(HOST.to_owned())]))
            .capability(Capability::Secrets(secrets.map(str::to_owned).to_vec()))
    }

    fn register(&self, registrar: &mut Registrar) {
        registrar.provide::<dyn MailSender>(|host| Ok(Arc::new(ResendSender::new(host))));
    }

    fn configured(&self, host: &HostHandle) -> Answer<()> {
        wire::api_key(host)?;
        let is_there = filled(host, fields::SIGNING_SECRET).is_some();
        if !is_there || reports::signing_secret(host).is_some() {
            return Ok(());
        }
        let log = "the signing secret has another form";
        Err(CallError::halt("not_complete", log).person(NO_SIGNING_SECRET))
    }

    async fn verify(&self, host: HostHandle) -> Answer<Verified> {
        ResendSender::new(host).verify().await
    }
}

fn credentials() -> CredentialsSchema {
    let secret = "Signing secret of the webhook for reports, whsec_…";
    CredentialsSchema::new(vec![
        CredentialField::secret(fields::API_KEY, "API key"),
        CredentialField::secret(fields::SIGNING_SECRET, secret).optional(),
    ])
}
