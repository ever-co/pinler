// SPDX-License-Identifier: Apache-2.0
//! Mails through a workspace's own account at Amazon SES, over its HTTP interface.
//!
//! An account is a region and an access key. With the address of a topic at Amazon SNS it also takes the reports, which
//! SES publishes there. The first request of a new topic asks whether it may send, and the plugin says yes to the one topic
//! the account names.
//!
//! SES knows no key of ours again and cannot look a mail up by it. Its page of errors says that a call may fail after the
//! mail was taken, so a 5xx and a lost answer are "not known" and never repeated here. A report brings our key back, and
//! that is how such a mail is settled.
//!
//! It writes its own `Message-ID`. What its public pages leave open, and what the plugin does until a real account has
//! shown it:
//!
//! - the part behind the `@` of that number. In the examples it is `email.amazonses.com` for `us-east-1` and
//!   `<region>.amazonses.com` for the others.
//! - whether a refusal names an address or its domain among the ones that are not verified. The plugin says "sandbox" only
//!   when the recipient stands there and the sender does not.

mod account;
mod certificates;
mod domains;
mod refusals;
mod regions;
mod reports;
mod sender;
mod signature;
mod topic;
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

use self::certificates::Certificates;
pub use self::reports::REPORTS;
use self::sender::SesSender;
pub use self::topic::WINDOW_MINUTES;

/// The id of the plugin.
pub const PLUGIN_ID: PluginId = PluginId::from_static("ever.mail-sender.ses");

/// The names of the fields of an account.
pub mod fields {
    /// The region of the account, such as `eu-west-1`.
    pub const REGION: &str = "region";
    /// The id of the access key.
    pub const KEY_ID: &str = "accessKeyId";
    /// The secret that belongs to it.
    pub const SECRET: &str = "secretAccessKey";
    /// The configuration set that publishes the reports.
    pub const CONFIGURATION_SET: &str = "configurationSet";
    /// The address of the topic they come through.
    pub const TOPIC: &str = "topic";
}

/// The plugin.
#[derive(Debug, Clone, Copy, Default)]
pub struct Ses;

#[async_trait]
impl Plugin for Ses {
    fn manifest(&self) -> Manifest {
        let summary = "Sends your e-mails through your own account at Amazon SES.";
        let hosts = regions::hosts().map(HostRule::Named).collect();
        Manifest::plugin(PLUGIN_ID, "Amazon SES", summary, Version::new(0, 1, 0))
            .provides::<dyn MailSender>()
            .credentials(credentials())
            .capability(Capability::Http(hosts))
            .capability(Capability::Secrets(vec![fields::SECRET.to_owned()]))
    }

    fn register(&self, registrar: &mut Registrar) {
        let certificates = Arc::new(Certificates::default());
        registrar.provide::<dyn MailSender>(move |host| {
            Ok(Arc::new(SesSender::new(host, Arc::clone(&certificates))))
        });
    }

    fn configured(&self, host: &HostHandle) -> Answer<()> {
        account::read(host)?;
        account::topic(host).map(|_| ())
    }

    async fn verify(&self, host: HostHandle) -> Answer<Verified> {
        SesSender::new(host, Arc::default()).verify().await
    }
}

fn credentials() -> CredentialsSchema {
    let set = "Configuration set, for the reports";
    let topic = "ARN of the Amazon SNS topic for the reports, with signature version 2 and without raw message delivery";
    CredentialsSchema::new(vec![
        CredentialField::plain(fields::REGION, "Region, such as eu-west-1"),
        CredentialField::plain(fields::KEY_ID, "Access key ID"),
        CredentialField::secret(fields::SECRET, "Secret access key"),
        CredentialField::plain(fields::CONFIGURATION_SET, set).optional(),
        CredentialField::plain(fields::TOPIC, topic).optional(),
    ])
}
