// SPDX-License-Identifier: Apache-2.0
//! The three mails of sign-in. Each goes after the change it reports was kept, straight to the mail provider and never
//! through the queue, so the link in it already works when it arrives and dies with its row. A mail that does not leave
//! is counted and logged without its address.

use ever_pinler_mail_api::{Address, Mail, Message, SenderName, details_of};
use ever_pinler_module_api::ModuleContext;

/// A mail and the link it carries.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Letter {
    /// Proves an address.
    Proof,
    /// Leads to a new password.
    Reset,
    /// Signs in.
    SignIn,
}

impl Letter {
    const fn subject(self) -> &'static str {
        match self {
            Self::Proof => "Verify your Pinler email address",
            Self::Reset => "Reset your Pinler password",
            Self::SignIn => "Sign in to Pinler",
        }
    }

    const fn instruction(self) -> &'static str {
        match self {
            Self::Proof => "Confirm this email address to open your research workspace.",
            Self::Reset => "Choose a new password for your research workspace.",
            Self::SignIn => "Open this single-use link to sign in. It expires in ten minutes.",
        }
    }

    /// Its name in the log and in the counter.
    const fn word(self) -> &'static str {
        match self {
            Self::Proof => "proof",
            Self::Reset => "reset",
            Self::SignIn => "sign_in",
        }
    }

    /// The message: the instruction, an empty line, the link.
    fn message(self, to: Address, link: &str) -> Message {
        Message {
            sender: SenderName::INSTALLATION,
            to: vec![to],
            subject: self.subject().to_owned(),
            text: format!("{}\n\n{link}", self.instruction()),
            html: None,
            message_id: None,
            headers: Vec::new(),
        }
    }
}

/// The mail did not leave. The reason is in the log.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct NotSent;

/// Sends one mail to one address.
pub(crate) async fn send(
    cx: &ModuleContext,
    letter: Letter,
    to: &str,
    link: &str,
) -> Result<(), NotSent> {
    let sent = try_to_send(cx, letter, to, link).await;
    if let Err(reason) = &sent {
        cx.metrics().count(
            "pinler_sign_in_mails_not_sent",
            &[("mail", letter.word())],
            1,
        );
        tracing::warn!(mail = letter.word(), %reason, "a sign-in mail was not sent");
    }
    sent.map_err(|_| NotSent)
}

/// Sends a mail after the answer has gone, so the time of the answer says nothing of the mail, nor of the address it
/// goes to. A mail that does not leave is counted and logged as one that is awaited.
pub(crate) fn send_later(cx: &ModuleContext, letter: Letter, to: String, link: String) {
    let cx = cx.clone();
    tokio::spawn(async move {
        let _sent = send(&cx, letter, &to, &link).await;
    });
}

async fn try_to_send(
    cx: &ModuleContext,
    letter: Letter,
    to: &str,
    link: &str,
) -> Result<(), String> {
    let address =
        Address::parse(to).map_err(|_| "the address is not one a mail server takes".to_owned())?;
    let mail = cx.provider::<dyn Mail>().await;
    let mail = mail.map_err(|why| why.to_string())?;
    let message = letter.message(address, link);
    let call = cx.installation_call();
    let sent = mail.send(&call, message).await;
    sent.map(|_| ()).map_err(|error| details_of(&error))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The three mails of `identity/password.json` and `identity/mail-link.json`, each with its link.
    #[test]
    fn each_mail_says_what_the_old_one_said() {
        let to = Address::parse("ana@example.test").expect("an address");
        let proof = Letter::Proof.message(
            to.clone(),
            "http://localhost:4311/api/auth/verify-email?token=t",
        );
        assert_eq!(proof.subject, "Verify your Pinler email address");
        let text = "Confirm this email address to open your research workspace.\n\nhttp://localhost:4311/api/auth/verify-email?token=t";
        assert_eq!(proof.text, text);
        let reset = Letter::Reset.message(to.clone(), "l");
        assert_eq!(reset.subject, "Reset your Pinler password");
        assert_eq!(
            reset.text,
            "Choose a new password for your research workspace.\n\nl"
        );
        let sign_in = Letter::SignIn.message(to, "l");
        assert_eq!(sign_in.subject, "Sign in to Pinler");
        let text = "Open this single-use link to sign in. It expires in ten minutes.\n\nl";
        assert_eq!(sign_in.text, text);
        assert_eq!(sign_in.sender, SenderName::INSTALLATION);
    }
}
