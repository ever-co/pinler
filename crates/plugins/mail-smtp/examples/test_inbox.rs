// SPDX-License-Identifier: Apache-2.0
//! Sends one made-up message, with its text and its HTML, to the local test inbox, through the plugin as the host
//! builds it. Start the inbox with `just mailpit`, run
//! `cargo run -p ever-pinler-plugin-mail-smtp --example test_inbox`, then open http://127.0.0.1:8025.
//!
//! It talks to 127.0.0.1:1025 only.

use std::collections::HashMap;
use std::sync::Arc;

use ever_pinler_core::clock::FixedClock;
use ever_pinler_core::env::Env;
use ever_pinler_mail_api::{Address, Header, Mail, Message, MessageId, Template};
use ever_pinler_plugin_api::host::HostHandle;
use ever_pinler_plugin_api::plugin::{Plugin, Registrar};
use ever_pinler_plugin_mail_smtp::MailSmtp;
use ever_pinler_test_utils::{TEST_NOW, call_in, two_workspaces};

const SIGN_IN: Template = Template::text(
    "sign-in",
    "Sign in to Pinler",
    "Open this single-use link to sign in. It expires in ten minutes.\n\n{{ url }}\n",
)
.with_html("<p>Open this single-use link to sign in. It expires in ten minutes.</p>\n<p><a href=\"{{ url }}\">{{ url }}</a></p>\n");

#[tokio::main]
async fn main() -> Result<(), String> {
    let values = HashMap::from([
        (
            "PINLER_AUTH_SMTP_URL".to_owned(),
            "smtp://127.0.0.1:1025".to_owned(),
        ),
        (
            "PINLER_AUTH_EMAIL_FROM".to_owned(),
            "Pinler <mail@example.com>".to_owned(),
        ),
    ]);
    let manifest = MailSmtp.manifest();
    let declared = Env::from_source(values)
        .declared(&manifest.env)
        .map_err(|problems| format!("{problems:?}"))?;
    let host = HostHandle::builder(manifest.id, Arc::new(FixedClock::at(TEST_NOW)))
        .env(declared)
        .build();
    let mut registrar = Registrar::default();
    MailSmtp.register(&mut registrar);
    let registration = registrar
        .into_registrations()
        .pop()
        .ok_or("nothing registered")?;
    let built = (registration.factory)(host).map_err(|error| error.log)?;
    let mail = built.get::<dyn Mail>().ok_or("not mail")?;
    let rendered = SIGN_IN
        .render(&HashMap::from([(
            "url",
            "https://app.example.com/sign-in?token=made-up&next=<home>",
        )]))
        .map_err(|error| error.to_string())?;
    let to = Address::parse("marie@example.com").map_err(|error| error.to_string())?;
    let id =
        MessageId::new("0195a000-test-inbox", "example.com").map_err(|error| error.to_string())?;
    let message = Message::new(vec![to], rendered)
        .message_id(id)
        .header(Header::auto_generated());
    let [acme, _] = two_workspaces();
    mail.send(&call_in(&acme), message)
        .await
        .map_err(|error| format!("{} {}", error.code, error.log))?;
    Ok(())
}
