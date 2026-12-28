// SPDX-License-Identifier: Apache-2.0
//! Why a delivery got no answer, in the words a person read before.
//!
//! An error of [`WebhookDelivery::deliver`](crate::WebhookDelivery::deliver) carries one of [`codes`] and, where the
//! old product showed one, its sentence in `person`. Every one of them but [`codes::BAD_DELIVERY`] is worth another
//! try later; the site knows a repeat by its id.

/// The codes of a failed delivery.
pub mod codes {
    /// The delivery cannot be sent as it is. Nothing went out.
    pub const BAD_DELIVERY: &str = "bad_delivery";
    /// The caller stopped waiting before anything was sent.
    pub const DEADLINE_PASSED: &str = "deadline_passed";
    /// The site took no connection, or the connection ended without an answer.
    pub const NOT_REACHED: &str = "not_reached";
    /// The site took the request and did not answer in time.
    pub const NO_ANSWER: &str = "no_answer";
    /// The address leads into a private network the operator did not open.
    pub const NOT_PUBLIC: &str = "not_public";
}

/// How long a site has to answer.
pub const ANSWER_SECONDS: u64 = 10;

/// The site took no connection, or ended it without an answer.
pub const NOT_REACHED: &str = "The site could not be reached.";

/// The address leads into a private network the operator did not open.
pub const NOT_PUBLIC: &str = "The site must resolve exclusively to public internet addresses.";

/// The site did not answer in time.
#[must_use]
pub fn no_answer() -> String {
    format!("The site did not answer within {ANSWER_SECONDS} seconds.")
}

/// The site answered with something else than 2xx.
#[must_use]
pub fn answered(status: u16) -> String {
    format!("The site answered {status}.")
}
