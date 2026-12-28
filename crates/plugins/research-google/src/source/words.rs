// SPDX-License-Identifier: Apache-2.0
//! What a person reads when Google gives nothing.

use ever_pinler_core::contract::CallError;
use ever_pinler_site_source_api::account_refused;

use super::session::NoAnswer;
use crate::Google;
use crate::wire::{Failed, Refused, Why};

/// The wait after a limit. Google asks to wait a quarter of an hour when the quota for a short time is used up
/// (`developers.google.com/webmaster-tools/limits`, read on 2026-12-24).
const LIMIT_WAIT_SECONDS: u64 = 900;
/// The wait after a failure on the side of Google that names none.
const BUSY_WAIT_SECONDS: u64 = 60;

const NOT_GRANTED: &str =
    "Google rejected this operation. Check the grant and enabled reporting APIs.";

/// The words of one of the two suppliers.
struct Words {
    not_connected: &'static str,
    sign_in_refused: &'static str,
    not_renewed: &'static str,
}

const SEARCH_CONSOLE: Words = Words {
    not_connected: "Connect Search Console with a property, then check again.",
    sign_in_refused: "Google refused the saved Search Console sign-in. Connect Search Console again, then check again.",
    not_renewed: "Google could not be reached to renew the Search Console sign-in.",
};

const ANALYTICS: Words = Words {
    not_connected: "Connect a Google account before selecting its reporting property.",
    sign_in_refused: "Google authorization expired or was revoked. Reconnect this provider.",
    not_renewed: "Google could not be reached to renew the Google Analytics sign-in.",
};

impl Google {
    const fn words(self) -> Words {
        match self {
            Self::SearchConsole => SEARCH_CONSOLE,
            Self::Analytics => ANALYTICS,
        }
    }

    /// What a person reads about a property the account may not read.
    pub(crate) fn cannot_read(self, property: &str) -> String {
        match self {
            Self::SearchConsole => {
                format!("The connected Google account cannot read {property} in Search Console.")
            }
            Self::Analytics => {
                format!("The connected Google account cannot read {property} in Google Analytics.")
            }
        }
    }

    /// What a person reads when no token came.
    pub(crate) const fn not_renewed(self) -> &'static str {
        self.words().not_renewed
    }
}

/// What Google was asked for.
#[derive(Debug, Clone, Copy)]
pub(crate) enum About<'a> {
    /// What the account reads.
    Account,
    /// The figures of a property.
    Property(&'a str),
}

impl NoAnswer {
    /// The failure of an operation.
    pub(crate) fn into_call(self, google: Google, about: About<'_>) -> CallError {
        let words = google.words();
        match self {
            Self::NotConnected => account_refused(words.not_connected),
            Self::SignInRefused => account_refused(words.sign_in_refused),
            Self::NotRenewed(failed) => {
                let log = failed.of_run(crate::token::SOURCE).log;
                let busy = CallError::retry("source_busy", log);
                busy.person(words.not_renewed).wait(BUSY_WAIT_SECONDS)
            }
            Self::Failed(failed) => failure(google, about, failed),
        }
    }
}

fn failure(google: Google, about: About<'_>, failed: Failed) -> CallError {
    let refused = match failed {
        Failed::NotAnswered(error) => return error.into(),
        Failed::Unreadable(error) => return error,
        Failed::Refused(refused) => refused,
    };
    let Refused { status, why, wait } = refused;
    let log = format!("Google answered {status}");
    match (why, about) {
        (Why::SignIn, _) => account_refused(google.words().sign_in_refused),
        (Why::NotAllowed, About::Account) => account_refused(NOT_GRANTED),
        (Why::NotAllowed, About::Property(property)) => {
            CallError::permanent("unknown_property", log).person(google.cannot_read(property))
        }
        (Why::Limit, _) => {
            CallError::retry("source_busy", log).wait(wait.unwrap_or(LIMIT_WAIT_SECONDS))
        }
        (Why::Busy, _) => {
            CallError::retry("source_busy", log).wait(wait.unwrap_or(BUSY_WAIT_SECONDS))
        }
        (Why::Wrong, _) => CallError::permanent("question_refused", log),
    }
}
