// SPDX-License-Identifier: Apache-2.0
//! How links are tried, as `data/links.yaml` says it: how many in an hour, how many at once, and which ones never.

use std::collections::BTreeMap;
use std::sync::LazyLock;

use ever_pinler_core::principal::WorkspaceKind;
use ever_pinler_db::DbErr;
use percent_encoding::percent_decode_str;
use serde::Deserialize;
use time::OffsetDateTime;
use url::Url;

use super::moment;
use crate::checks::rules::filled;

const FILE: &str = include_str!("../../../data/links.yaml");

static BUILT_IN: LazyLock<Result<LinkRules, String>> = LazyLock::new(|| LinkRules::read(FILE));

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct LinkRules {
    /// How many tries all projects of a workspace have in an hour, and those of a visitor without an account.
    tries_of_a_workspace_in_an_hour: i32,
    tries_of_a_visitor_in_an_hour: i32,
    /// How many tries a project has in an hour, and how many of them at one host.
    pub(super) tries_in_an_hour: i32,
    pub(super) tries_of_a_host_in_an_hour: i32,
    /// How many addresses of one host this server opens at the same time.
    pub(super) of_a_host_at_once: usize,
    never: Never,
    says: Says,
}

/// What is said of an address that has no answer.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
struct Says {
    not_opened: String,
    later: String,
}

/// The addresses that nobody opens.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
struct Never {
    secret_from: usize,
    /// By language.
    words: BTreeMap<String, Vec<String>>,
}

impl LinkRules {
    /// The rules this program comes with.
    pub(crate) fn built_in() -> Result<&'static Self, DbErr> {
        BUILT_IN
            .as_ref()
            .map_err(|problem| DbErr::Custom(problem.clone()))
    }

    fn read(file: &str) -> Result<Self, String> {
        serde_saphyr::from_str(file).map_err(|error| error.to_string())
    }

    /// How many tries a workspace of this kind has in an hour, in all projects together.
    pub(super) const fn of_a_workspace(&self, kind: Option<WorkspaceKind>) -> i32 {
        match kind {
            Some(WorkspaceKind::Visitor | WorkspaceKind::Demo) => {
                self.tries_of_a_visitor_in_an_hour
            }
            Some(WorkspaceKind::Operator | WorkspaceKind::Personal | WorkspaceKind::Team)
            | None => self.tries_of_a_workspace_in_an_hour,
        }
    }

    pub(crate) fn of_one_nobody_opens(&self) -> &str {
        &self.says.not_opened
    }

    /// What is said of an address that waits until then.
    pub(crate) fn of_one_that_waits(&self, until: OffsetDateTime) -> String {
        filled(&self.says.later, &[("time", &moment(until))])
    }

    /// Whether opening this address may do something, such as leaving a list. It says too often rather than too seldom.
    pub(super) fn may_be_used_up(&self, address: &Url) -> bool {
        let path = address.path_segments().into_iter().flatten();
        let path = path.map(|part| percent_decode_str(part).decode_utf8_lossy().into_owned());
        let query = address.query_pairs();
        let query = query.flat_map(|(name, value)| [name.into_owned(), value.into_owned()]);
        let parts: Vec<String> = path.chain(query).collect();
        if parts.iter().any(|part| self.is_a_secret(part)) {
            return true;
        }
        let host = address.host_str().map(str::to_owned);
        let mut parts = parts.into_iter().chain(host);
        parts.any(|part| self.is_named(&part.to_lowercase()))
    }

    fn is_named(&self, part: &str) -> bool {
        let mut words = self.never.words.values().flatten();
        words.any(|word| part.contains(word.as_str()))
    }

    /// Whether letters and digits are mixed in it as in no name, in one long word or in most of several. In
    /// `10-tips-for-letters-in-2026` every word is one or the other.
    fn is_a_secret(&self, part: &str) -> bool {
        let words = part.split(|letter: char| !letter.is_ascii_alphanumeric());
        let (mut all, mut mixed) = (0, 0);
        for word in words {
            let has_digits = word.bytes().any(|byte| byte.is_ascii_digit());
            let has_letters = word.bytes().any(|byte| byte.is_ascii_alphabetic());
            all += word.len();
            if has_digits && has_letters {
                mixed += word.len();
            }
        }
        let from = self.never.secret_from;
        mixed >= from || (all >= from && mixed * 2 >= all)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn is_left_alone(address: &str) -> bool {
        let rules = LinkRules::built_in().expect("the file");
        rules.may_be_used_up(&Url::parse(address).expect("an address"))
    }

    #[test]
    fn an_address_that_may_do_something_is_left_alone() {
        let addresses = [
            "https://slotwise.test/unsubscribe/5",
            "https://slotwise.test/email/OptOut?id=5",
            "https://slotwise.test/list?action=opt-out",
            "https://unsubscribe.slotwise.test/5",
            "https://slotwise.test/newsletter/abmelden",
            "https://slotwise.test/anmeldung/best%C3%A4tigen",
            "https://slotwise.test/BEST%C3%84TIGUNG/5",
            "https://slotwise.test/passwordreset",
            "https://slotwise.test/login?magic_link=5",
            "https://slotwise.test/?token=5",
            "https://slotwise.test/invites/5",
            "https://slotwise.test/files/a.pdf?X-Amz-Signature=5",
            "https://slotwise.test/r/Zk3vQ9xT7bLm2NpR8sWc4YdF",
            "https://slotwise.test/r?Zk3vQ9xT7bLm2NpR8sWc4YdF",
            "https://slotwise.test/r?to=Zk3vQ9xT-7bLm2NpR_8sWc4YdFa",
            "https://slotwise.test/join/3f2a1b9c-7d3e-4c5f-8a9b-0c1d2e3f4a5b",
            "https://slotwise.test/join/12345678-1234-4c5f-8a9b-0c1d2e3f4a5b",
            "https://slotwise.test/a-long-name-for-a-page-that-goes-on/Zk3vQ9xT7bLm2NpR8sWc4YdF",
            "https://slotwise.test/termin/stornieren/5",
        ];
        for address in addresses {
            assert!(is_left_alone(address), "{address}");
        }
    }

    #[test]
    fn a_page_that_people_read_is_tried() {
        let addresses = [
            "https://slotwise.test/",
            "https://slotwise.test/blog/10-tips-for-better-newsletters-in-2026",
            "https://slotwise.test/pricing?utm_source=newsletter&utm_campaign=spring-2026",
            "https://slotwise.test/iphone15-pro-max-review",
            "https://slotwise.test/orders/123456789012345678901234567890",
            "https://slotwise.test/thequickbrownfoxjumpsoverthelazydog",
            "https://slotwise.test/r/Zk3vQ9xT7bLm2NpR8sWc4Yd",
            "https://slotwise.test/%E4%BA%88%E7%B4%84%E3%81%AE%E6%96%B9%E6%B3%95",
        ];
        for address in addresses {
            assert!(!is_left_alone(address), "{address}");
        }
    }

    #[test]
    fn what_is_said_of_one_without_an_answer_fills_its_places() {
        let rules = LinkRules::built_in().expect("the file");
        let waits = rules.of_one_that_waits(ever_pinler_test_utils::TEST_NOW);
        assert!(waits.ends_with(" 09:00 UTC on 2 March 2026."), "{waits}");
        assert!(!rules.of_one_nobody_opens().contains('{'));
    }
}
