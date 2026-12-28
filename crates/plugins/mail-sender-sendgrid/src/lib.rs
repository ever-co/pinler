// SPDX-License-Identifier: Apache-2.0
//! Mails through a workspace's own account at SendGrid, over its HTTP interface.
//!
//! An account is one key, and the region it was made in. With the verification key of its event webhook it also takes the
//! reports of the service.
//!
//! SendGrid knows no key of ours again and cannot look a mail up by it, so a mail whose answer was lost is "not known" and
//! never repeated here. A report brings our key back, and that is how such a mail is settled.
//!
//! What its public pages leave open, and what the plugin does until a real account has shown it:
//!
//! - whether our `Message-ID` arrives. It is no reserved header, so ours is sent and named, and the description does not
//!   promise it.
//! - whether a repeated request is signed with the time of the first one. A request may be 25 hours old, because SendGrid
//!   repeats one for 24.
//! - the unit of the time at which a limit opens again. No pause is named then, and the sender takes its own.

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
pub use self::sender::{LARGEST_MAIL, SendGridSender};

/// The id of the plugin.
pub const PLUGIN_ID: PluginId = PluginId::from_static("ever.mail-sender.sendgrid");

/// The host of every account that was not made in the European Union.
pub const HOST: &str = "api.sendgrid.com";
/// The host of an account in the European Union.
pub const EU_HOST: &str = "api.eu.sendgrid.com";

/// The names of the fields of an account.
pub mod fields {
    /// The key of the account.
    pub const API_KEY: &str = "apiKey";
    /// Where the account is: `eu`, or nothing.
    pub const REGION: &str = "region";
    /// The public key with which the requests of the event webhook are checked.
    pub const VERIFICATION_KEY: &str = "verificationKey";
}

/// What a person reads who copied something else as the verification key.
const NO_VERIFICATION_KEY: &str = "This is no verification key. Copy it from the security features of the event webhook at SendGrid, after signature verification is switched on there.";

/// The plugin.
#[derive(Debug, Clone, Copy, Default)]
pub struct SendGrid;

#[async_trait]
impl Plugin for SendGrid {
    fn manifest(&self) -> Manifest {
        let summary = "Sends your e-mails through your own account at SendGrid.";
        let hosts = [HOST, EU_HOST].map(|host| HostRule::Named(host.to_owned()));
        Manifest::plugin(PLUGIN_ID, "SendGrid", summary, Version::new(0, 1, 0))
            .provides::<dyn MailSender>()
            .credentials(credentials())
            .capability(Capability::Http(hosts.to_vec()))
            .capability(Capability::Secrets(vec![fields::API_KEY.to_owned()]))
    }

    fn register(&self, registrar: &mut Registrar) {
        registrar.provide::<dyn MailSender>(|host| Ok(Arc::new(SendGridSender::new(host))));
    }

    fn configured(&self, host: &HostHandle) -> Answer<()> {
        wire::api_key(host)?;
        wire::server(host)?;
        let is_there = filled(host, fields::VERIFICATION_KEY).is_some();
        if !is_there || reports::verification_key(host).is_some() {
            return Ok(());
        }
        let log = "the verification key has another form";
        Err(CallError::halt("not_complete", log).person(NO_VERIFICATION_KEY))
    }

    async fn verify(&self, host: HostHandle) -> Answer<Verified> {
        SendGridSender::new(host).verify().await
    }
}

fn credentials() -> CredentialsSchema {
    let region = "Region: eu for an account in the European Union, otherwise empty";
    let key = "Verification key of the event webhook, for the reports";
    CredentialsSchema::new(vec![
        CredentialField::secret(fields::API_KEY, "API key"),
        CredentialField::plain(fields::REGION, region).optional(),
        CredentialField::plain(fields::VERIFICATION_KEY, key).optional(),
    ])
}
