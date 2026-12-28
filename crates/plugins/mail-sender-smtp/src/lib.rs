// SPDX-License-Identifier: Apache-2.0
//! Mails through a workspace's own mail server, over SMTP. It works with nearly every provider and with a server of one's
//! own, so no workspace is left without a way to send.
//!
//! An account is a server, a user name and a password. The connection comes from the host, which lets it go to that
//! server alone, at the ports 465, 587 and 2525. It is encrypted before a user name leaves. A server that offers no
//! encryption is not used.
//!
//! SMTP knows no key of ours and cannot look a mail up, so a mail whose answer was lost after its last line stays
//! "not known" and never goes again by itself. It sends no reports: a bounce comes as a mail. Our key stands in the
//! header `X-Pinler-Key`, by which a bounce finds its mail.

mod account;
mod refusals;
mod sender;

use std::sync::Arc;

use ever_pinler_core::async_trait;
use ever_pinler_core::capability::{Capability, HostRule, TcpRule};
use ever_pinler_core::contract::Answer;
use ever_pinler_core::name::PluginId;
use ever_pinler_mail_sender_api::MailSender;
use ever_pinler_plugin_api::Version;
use ever_pinler_plugin_api::host::HostHandle;
use ever_pinler_plugin_api::manifest::Manifest;
use ever_pinler_plugin_api::plugin::{Plugin, Registrar, Verified};
use ever_pinler_plugin_api::settings::{CredentialField, CredentialsSchema};

pub use self::account::PORTS;
pub use self::sender::{KEY_HEADER, STREAM_HEADER, SmtpSender};

/// The id of the plugin.
pub const PLUGIN_ID: PluginId = PluginId::from_static("ever.mail-sender.smtp");

/// The names of the fields of an account.
pub mod fields {
    /// The name of the server.
    pub const HOST: &str = "host";
    /// Its port.
    pub const PORT: &str = "port";
    /// When it encrypts: `start` or `later`.
    pub const ENCRYPTION: &str = "encryption";
    /// The user name.
    pub const USER: &str = "user";
    /// The password.
    pub const PASSWORD: &str = "password";
}

/// The plugin.
#[derive(Debug, Clone, Copy, Default)]
pub struct Smtp;

#[async_trait]
impl Plugin for Smtp {
    fn manifest(&self) -> Manifest {
        let summary = "Sends your e-mails through your own mail server or mail provider.";
        let server = TcpRule {
            host: HostRule::InSetting(fields::HOST.to_owned()),
            ports: PORTS.to_vec(),
        };
        Manifest::plugin(PLUGIN_ID, "SMTP", summary, Version::new(0, 1, 0))
            .provides::<dyn MailSender>()
            .credentials(credentials())
            .capability(Capability::Tcp(vec![server]))
            .capability(Capability::Secrets(vec![fields::PASSWORD.to_owned()]))
    }

    fn register(&self, registrar: &mut Registrar) {
        registrar.provide::<dyn MailSender>(|host| Ok(Arc::new(SmtpSender::new(host))));
    }

    fn configured(&self, host: &HostHandle) -> Answer<()> {
        account::read(host).map(|_| ())
    }

    async fn verify(&self, host: HostHandle) -> Answer<Verified> {
        SmtpSender::new(host).verify().await
    }
}

fn credentials() -> CredentialsSchema {
    let port = "Port: 465, 587 or 2525; empty for the usual one";
    let encryption = "Encryption: start or later; empty when the port says it";
    CredentialsSchema::new(vec![
        CredentialField::plain(fields::HOST, "Mail server, such as smtp.example.com"),
        CredentialField::plain(fields::PORT, port).optional(),
        CredentialField::plain(fields::ENCRYPTION, encryption).optional(),
        CredentialField::plain(fields::USER, "User name"),
        CredentialField::secret(fields::PASSWORD, "Password, or an app password"),
    ])
}
