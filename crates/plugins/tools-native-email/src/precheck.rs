// SPDX-License-Identifier: Apache-2.0
//! The check of a list: each address is kept or dropped with its reason. The domains are looked up a few at a time, once
//! each, and only whether they exist is asked.

use std::collections::BTreeSet;

use ever_pinler_catalog_api::Provider;
use ever_pinler_plugin_api::outbound::{Outbound, Reason};
use futures_util::future::join_all;
use serde_json::{Map, Value};

use crate::address::{Address, read};

/// The most domains one run looks up; the others are kept without a look.
pub(crate) const MOST_LOOKUPS: usize = 200;
/// How many lookups run at once.
const AT_ONCE: usize = 8;

const WRONG_FORM: &str = "The address has no valid form.";
const TWICE: &str = "The same address stands earlier in the list.";
const THROWAWAY: &str = "The domain hands out throwaway addresses.";
const NO_DOMAIN: &str = "The domain does not exist.";
const ROLE: &str = "A role address, not a person.";

/// The lists of the service's file: domains that hand out throwaway addresses, and the names of roles.
#[derive(Debug, Clone, Default)]
pub(crate) struct Lists {
    throwaway: BTreeSet<String>,
    roles: BTreeSet<String>,
}

impl Lists {
    /// The lists `disposable` and `roles` of the service, by their words.
    pub(crate) fn of(provider: &Provider) -> Self {
        let words = |name: &str| -> BTreeSet<String> {
            let list = provider.words.get(name);
            list.map_or_default(|list| list.keys().map(|word| word.to_ascii_lowercase()).collect())
        };
        Self {
            throwaway: words("disposable"),
            roles: words("roles"),
        }
    }

    /// Whether the domain, or a domain it stands below, hands out throwaway addresses.
    fn is_throwaway(&self, domain: &str) -> bool {
        let mut name = domain;
        loop {
            if self.throwaway.contains(name) {
                return true;
            }
            let Some((_, parent)) = name.split_once('.') else {
                return false;
            };
            name = parent;
        }
    }

    fn is_role(&self, address: &Address) -> bool {
        let local = address.local.to_ascii_lowercase();
        let name = local.split('+').next().unwrap_or_default();
        self.roles.contains(name)
    }
}

/// The rows of the answer, and the number of lookups made.
pub(crate) async fn precheck(
    outbound: &dyn Outbound,
    emails: &[String],
    lists: &Lists,
) -> (Vec<Value>, u32) {
    let read: Vec<Option<Address>> = emails.iter().map(|given| read(given)).collect();
    let mut domains: Vec<&str> = Vec::new();
    for address in read.iter().flatten() {
        let domain = address.domain.as_str();
        if !domains.contains(&domain) && !lists.is_throwaway(domain) {
            domains.push(domain);
        }
    }
    domains.truncate(MOST_LOOKUPS);
    let calls = u32::try_from(domains.len()).unwrap_or(u32::MAX);
    let missing = missing(outbound, domains).await;
    let mut seen = BTreeSet::new();
    let rows = emails.iter().zip(read).map(|(given, address)| {
        let Some(address) = address else {
            return row(given.trim(), false, Some(WRONG_FORM));
        };
        let text = address.text();
        let first = seen.insert(text.to_ascii_lowercase());
        let (keep, reason) = if !first {
            (false, Some(TWICE))
        } else if lists.is_throwaway(&address.domain) {
            (false, Some(THROWAWAY))
        } else if missing.contains(&address.domain) {
            (false, Some(NO_DOMAIN))
        } else if lists.is_role(&address) {
            (true, Some(ROLE))
        } else {
            (true, None)
        };
        row(&text, keep, reason)
    });
    (rows.collect(), calls)
}

/// The domains that do not exist, looked up a few at a time. One whose lookup fails for another reason is taken to exist.
async fn missing(outbound: &dyn Outbound, domains: Vec<&str>) -> BTreeSet<String> {
    let mut missing = BTreeSet::new();
    for group in domains.chunks(AT_ONCE) {
        let lookups: Vec<_> = group
            .iter()
            .map(|domain| outbound.text_records(domain))
            .collect();
        let answers = join_all(lookups).await;
        for (domain, answer) in group.iter().zip(answers) {
            if answer.is_err_and(|error| error.reason == Reason::NameNotFound) {
                missing.insert((*domain).to_owned());
            }
        }
    }
    missing
}

fn row(email: &str, keep: bool, reason: Option<&str>) -> Value {
    let mut row = Map::new();
    row.insert("email".to_owned(), Value::String(email.to_owned()));
    row.insert("keep".to_owned(), Value::Bool(keep));
    if let Some(reason) = reason {
        row.insert("reason".to_owned(), Value::String(reason.to_owned()));
    }
    Value::Object(row)
}
