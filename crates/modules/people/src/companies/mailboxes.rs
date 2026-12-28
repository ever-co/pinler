// SPDX-License-Identifier: Apache-2.0
//! The services where everybody can have a mailbox. An address there says nothing about where somebody works.

use std::collections::BTreeSet;
use std::sync::LazyLock;

use serde::Deserialize;

use super::words::at_or_above;

/// The list by which mail is sent, so there is one of it. It is read while this is built, and nothing of the other module
/// runs or is asked here.
const LIST: &str = include_str!("../../../delivery/data/mailbox-providers.yaml");

#[derive(Deserialize)]
struct Providers {
    domains: BTreeSet<String>,
}

/// Whether everybody can have an address at this site, or at one above it: `vip.qq.com` is one of `qq.com`. Without the list
/// nobody's address names a company.
pub(super) fn is_for_everybody(site: &str) -> bool {
    static PROVIDERS: LazyLock<Option<Providers>> =
        LazyLock::new(|| serde_saphyr::from_str(LIST).ok());
    let providers = PROVIDERS.as_ref();
    providers.is_none_or(|providers| at_or_above(site).any(|site| providers.domains.contains(site)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_mailbox_everybody_can_have_is_no_company() {
        for site in [
            "gmail.com",
            "gmx.de",
            "outlook.com",
            "proton.me",
            "vip.qq.com",
        ] {
            assert!(is_for_everybody(site), "{site}");
        }
        for site in ["example.com", "mail.example.com", "gmail.com.example"] {
            assert!(!is_for_everybody(site), "{site}");
        }
    }
}
