// SPDX-License-Identifier: Apache-2.0
//! Mails through a workspace's own account at Mailgun, over its HTTP interface.
//!
//! An account is one key, the domain it sends for, and the region that domain was added in. With the signing key of its
//! webhooks it also takes the reports of the service.
//!
//! Mailgun knows no key of ours again and does not say how soon a mail can be found, so a mail whose answer was lost is
//! "not known" and never repeated here. A report brings our key back, and that is how such a mail is settled.
//!
//! What its public pages leave open, and what the plugin does until a real account has shown it:
//!
//! - whether our `Message-ID` arrives. It is handed over and named, and the description does not promise it.
//! - whether a repeated report brings the token of the first one. Both cases count once: a token counts once, and so does
//!   the id of the report.
//! - what a key that may only send is answered to other questions. It is told from a wrong one by a mail without anything
//!   in it, see the check of an account in the sender.

mod domains;
mod refusals;
mod reports;
mod sender;
mod wire;

use std::sync::Arc;

use ever_pinler_core::async_trait;
use ever_pinler_core::capability::{Capability, HostRule};
use ever_pinler_core::contract::Answer;
use ever_pinler_core::name::PluginId;
use ever_pinler_mail_sender_api::MailSender;
use ever_pinler_plugin_api::Version;
use ever_pinler_plugin_api::host::HostHandle;
use ever_pinler_plugin_api::manifest::Manifest;
use ever_pinler_plugin_api::plugin::{Plugin, Registrar, Verified};
use ever_pinler_plugin_api::settings::{CredentialField, CredentialsSchema};

pub use self::reports::{REPORTS, WINDOW_MINUTES};
pub use self::sender::{LARGEST_MAIL, MailgunSender};

/// The id of the plugin.
pub const PLUGIN_ID: PluginId = PluginId::from_static("ever.mail-sender.mailgun");

/// The host of every domain that was not added in the European Union.
pub const HOST: &str = "api.mailgun.net";
/// The host of a domain in the European Union.
pub const EU_HOST: &str = "api.eu.mailgun.net";

/// The names of the fields of an account.
pub mod fields {
    /// The key of the account, or one that may only send for its domain.
    pub const API_KEY: &str = "apiKey";
    /// The domain it sends for, as it stands at Mailgun.
    pub const DOMAIN: &str = "domain";
    /// Where the domain was added: `eu`, or nothing.
    pub const REGION: &str = "region";
    /// The key with which Mailgun signs its webhooks.
    pub const SIGNING_KEY: &str = "signingKey";
}

/// The plugin.
#[derive(Debug, Clone, Copy, Default)]
pub struct Mailgun;

#[async_trait]
impl Plugin for Mailgun {
    fn manifest(&self) -> Manifest {
        let summary = "Sends your e-mails through your own account at Mailgun.";
        let hosts = [HOST, EU_HOST].map(|host| HostRule::Named(host.to_owned()));
        let secrets = [fields::API_KEY, fields::SIGNING_KEY].map(str::to_owned);
        Manifest::plugin(PLUGIN_ID, "Mailgun", summary, Version::new(0, 1, 0))
            .provides::<dyn MailSender>()
            .credentials(credentials())
            .capability(Capability::Http(hosts.to_vec()))
            .capability(Capability::Secrets(secrets.to_vec()))
    }

    fn register(&self, registrar: &mut Registrar) {
        registrar.provide::<dyn MailSender>(|host| Ok(Arc::new(MailgunSender::new(host))));
    }

    fn configured(&self, host: &HostHandle) -> Answer<()> {
        wire::api_key(host)?;
        wire::domain(host)?;
        wire::server(host)?;
        Ok(())
    }

    async fn verify(&self, host: HostHandle) -> Answer<Verified> {
        MailgunSender::new(host).verify().await
    }
}

fn credentials() -> CredentialsSchema {
    let region = "Region: eu for a domain in the European Union, otherwise empty";
    let key = "Signing key of the webhooks, for the reports";
    CredentialsSchema::new(vec![
        CredentialField::secret(fields::API_KEY, "API key"),
        CredentialField::plain(fields::DOMAIN, "Domain, as it stands at Mailgun"),
        CredentialField::plain(fields::REGION, region).optional(),
        CredentialField::secret(fields::SIGNING_KEY, key).optional(),
    ])
}
