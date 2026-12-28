// SPDX-License-Identifier: Apache-2.0
//! Who may call a service that sends mail. A plugin of this build was read by whoever built it. One from outside calls
//! such a service only when it fills a contract that `delivery` asks, so no mail leaves around it.

use ever_pinler_core::capability::{Capability, HostRule};
use ever_pinler_core::mail_services::{ONE_WAY_OUT, is_one, is_one_below};
use ever_pinler_plugin_api::manifest::{Layer, Manifest};

/// The contracts through which a plugin gives its mails to `delivery`.
const SEAMS: [&str; 2] = ["mail.sender", "mailbox"];

/// Whether this plugin may call a mail service.
pub(crate) fn may_send_mail(manifest: &Manifest) -> bool {
    let mut provided = manifest.provides.iter();
    manifest.layer == Layer::Compiled
        || provided.any(|one| SEAMS.contains(&one.contract.name.as_str()))
}

/// The host of a mail service that a plugin names and may not call.
pub(crate) fn mail_problem(manifest: &Manifest) -> Option<String> {
    if may_send_mail(manifest) {
        return None;
    }
    let host = manifest.capabilities.iter().find_map(host_of_a_service)?;
    Some(format!(
        "it calls {host}, a mail service, and fills neither mail.sender nor mailbox. {ONE_WAY_OUT}"
    ))
}

fn host_of_a_service(capability: &Capability) -> Option<&str> {
    let Capability::Http(rules) = capability else {
        return None;
    };
    rules.iter().find_map(|rule| match rule {
        HostRule::Named(name) if is_one(name) => Some(name.as_str()),
        HostRule::Below(name) if is_one_below(name) => Some(name.as_str()),
        _ => None,
    })
}
