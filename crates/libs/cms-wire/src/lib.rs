// SPDX-License-Identifier: Apache-2.0
//! What the plugins of `publish.target@1` share: requests to the site of a workspace.
//!
//! The address comes from a stranger, so every request goes through the guarded client of the host. It has
//! [`REQUEST_SECONDS`] and [`ANSWER_BYTES`], and a redirect is given back as it is: the site then hears the sign-in at
//! no other address. A plugin adds its routes, its headers and the reading of an answer.

mod read;
mod site;
#[cfg(feature = "testing")]
pub mod testing;

pub use read::{id, moment, name, part, slug, text, web_address, without_sign_in};
pub use site::{Site, SiteAnswer, json};

use ever_pinler_core::contract::Answer;
use ever_pinler_core::env::EnvVar;
use ever_pinler_plugin_api::plugin::Verified;
use ever_pinler_publish_target_api::PRIVATE_HOSTS;
use ever_pinler_publish_target_api::failure::is_worth_another_try;

/// The longest answer of a site that is read.
pub const ANSWER_BYTES: u64 = 2_000_000;

/// How the site sees Pinler.
pub const AGENT: &str = "EverPinler/0.1";

/// The variable that opens the network of the installation, for the manifest of a plugin.
#[must_use]
pub fn private_hosts() -> EnvVar {
    EnvVar::optional(
        PRIVATE_HOSTS,
        "true lets Pinler publish to sites on the installation's own network, over plain HTTP too.",
    )
}

/// What a check of saved credentials found. `checked` is the [verdict](ever_pinler_publish_target_api::Account::verdict)
/// on the account. A site that cannot be asked now is an error, not a refusal.
pub fn verified(checked: Answer<Result<String, String>>) -> Answer<Verified> {
    match checked {
        Ok(Ok(note)) => Ok(Verified::Works { note: Some(note) }),
        Ok(Err(sentence)) => Ok(Verified::Refused { sentence }),
        Err(error) if !is_worth_another_try(&error) => {
            let sentence = error.person.unwrap_or(error.log);
            Ok(Verified::Refused { sentence })
        }
        Err(error) => Err(error),
    }
}
