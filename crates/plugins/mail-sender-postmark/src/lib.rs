// SPDX-License-Identifier: Apache-2.0
//! Mails through a workspace's own account at Postmark, over its HTTP interface.
//!
//! An account is one server there: its token, and the names of its two streams, one for a mail somebody waits for and one
//! for a mail to many. With a user name and a password it also takes the reports of the service; with the token of the
//! whole account it reads the DNS records of a domain.
//!
//! Our key travels in the metadata of a mail and comes back with every report. That is how a mail whose answer was lost is
//! settled: it is "not known" and never repeated here. Postmark is told to count neither opens nor links, and a report of
//! an open that comes anyway is dropped.
//!
//! What its public pages leave open, and what the plugin does until a real account has shown it:
//!
//! - whether our `Message-ID` is kept over HTTP. The page says so for SMTP only. The plugin asks for it in the way that
//!   page names and does not promise it.
//! - how long the search for a mail by our key lags behind, and what it says in an account that keeps no mails. A wrong
//!   "not sent" makes a second mail, so the plugin cannot say whether one went out.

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

pub use self::reports::REPORTS;
pub use self::sender::{LARGEST_MAIL, PostmarkSender};

/// The id of the plugin.
pub const PLUGIN_ID: PluginId = PluginId::from_static("ever.mail-sender.postmark");

/// The one host it calls.
pub const HOST: &str = "api.postmarkapp.com";

/// The names of the fields of an account.
pub mod fields {
    /// The token of the server.
    pub const SERVER_TOKEN: &str = "serverToken";
    /// The stream of a mail somebody waits for.
    pub const SERVICE_STREAM: &str = "serviceStream";
    /// The stream of a mail to many.
    pub const BULK_STREAM: &str = "bulkStream";
    /// The user name in the address for reports.
    pub const REPORT_USER: &str = "reportUser";
    /// The password in the address for reports.
    pub const REPORT_PASSWORD: &str = "reportPassword";
    /// The token of the whole account.
    pub const ACCOUNT_TOKEN: &str = "accountToken";
}

/// What a person reads who filled in one half of what proves a report.
const HALF_A_PROOF: &str = "Reports need a user name and a password. Fill in both, or neither.";

/// The plugin.
#[derive(Debug, Clone, Copy, Default)]
pub struct Postmark;

#[async_trait]
impl Plugin for Postmark {
    fn manifest(&self) -> Manifest {
        let summary = "Sends your e-mails through your own account at Postmark.";
        let secrets = [
            fields::SERVER_TOKEN,
            fields::REPORT_PASSWORD,
            fields::ACCOUNT_TOKEN,
        ];
        Manifest::plugin(PLUGIN_ID, "Postmark", summary, Version::new(0, 1, 0))
            .provides::<dyn MailSender>()
            .credentials(credentials())
            .capability(Capability::Http(vec![HostRule::Named(HOST.to_owned())]))
            .capability(Capability::Secrets(secrets.map(str::to_owned).to_vec()))
    }

    fn register(&self, registrar: &mut Registrar) {
        registrar.provide::<dyn MailSender>(|host| Ok(Arc::new(PostmarkSender::new(host))));
    }

    fn configured(&self, host: &HostHandle) -> Answer<()> {
        wire::server_token(host)?;
        let user = filled(host, fields::REPORT_USER).is_some();
        let password = filled(host, fields::REPORT_PASSWORD).is_some();
        if user == password {
            return Ok(());
        }
        let log = "half of what proves a report is there";
        Err(CallError::halt("not_complete", log).person(HALF_A_PROOF))
    }

    async fn verify(&self, host: HostHandle) -> Answer<Verified> {
        PostmarkSender::new(host).verify().await
    }
}

/// One server at Postmark, and what is optional beside its token.
fn credentials() -> CredentialsSchema {
    let service = "Stream for single e-mails; empty for outbound, the first one Postmark makes";
    let bulk = "Stream for newsletters; empty for broadcast, the first one Postmark makes";
    let account = "Account API token, to read the DNS records of your domains";
    CredentialsSchema::new(vec![
        CredentialField::secret(fields::SERVER_TOKEN, "Server API token"),
        CredentialField::plain(fields::SERVICE_STREAM, service).optional(),
        CredentialField::plain(fields::BULK_STREAM, bulk).optional(),
        CredentialField::plain(fields::REPORT_USER, "User name in the address for reports")
            .optional(),
        CredentialField::secret(
            fields::REPORT_PASSWORD,
            "Password in the address for reports",
        )
        .optional(),
        CredentialField::secret(fields::ACCOUNT_TOKEN, account).optional(),
    ])
}
