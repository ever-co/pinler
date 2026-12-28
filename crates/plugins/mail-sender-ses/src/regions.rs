// SPDX-License-Identifier: Apache-2.0
//! The regions where Amazon SES answers.
//!
//! From <https://docs.aws.amazon.com/general/latest/gr/ses.html>, read on 2026-12-24. The list stands here and is no
//! pattern, because anybody can have a name below `amazonaws.com`: the key of a workspace goes to these hosts and nowhere
//! else. A new region is a line here.

const REGIONS: [&str; 34] = [
    "us-east-1",
    "us-east-2",
    "us-west-1",
    "us-west-2",
    "af-south-1",
    "ap-east-2",
    "ap-northeast-1",
    "ap-northeast-2",
    "ap-northeast-3",
    "ap-south-1",
    "ap-south-2",
    "ap-southeast-1",
    "ap-southeast-2",
    "ap-southeast-3",
    "ap-southeast-4",
    "ap-southeast-5",
    "ap-southeast-6",
    "ap-southeast-7",
    "ca-central-1",
    "ca-west-1",
    "eu-central-1",
    "eu-central-2",
    "eu-north-1",
    "eu-south-1",
    "eu-south-2",
    "eu-west-1",
    "eu-west-2",
    "eu-west-3",
    "il-central-1",
    "me-south-1",
    "mx-central-1",
    "sa-east-1",
    "us-gov-east-1",
    "us-gov-west-1",
];

/// The region whose mails carry no region in their number.
const FIRST: &str = "us-east-1";

/// A region of the list.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Region(&'static str);

impl Region {
    /// The region a person typed.
    pub(crate) fn find(typed: &str) -> Option<Self> {
        let is_it = |one: &&&str| one.eq_ignore_ascii_case(typed);
        REGIONS.iter().find(is_it).map(|name| Self(name))
    }

    pub(crate) const fn as_str(self) -> &'static str {
        self.0
    }

    /// The host that takes mails.
    pub(crate) fn mail_host(self) -> String {
        format!("email.{}.amazonaws.com", self.0)
    }

    /// The host of the topics, which also holds the certificates they are signed with.
    pub(crate) fn topic_host(self) -> String {
        format!("sns.{}.amazonaws.com", self.0)
    }

    /// Where bounces go for a domain that has its own sender address.
    pub(crate) fn feedback_host(self) -> String {
        format!("feedback-smtp.{}.amazonses.com", self.0)
    }

    /// The part behind the `@` in the number of a mail.
    pub(crate) fn number_domain(self) -> String {
        let place = if self.0 == FIRST { "email" } else { self.0 };
        format!("{place}.amazonses.com")
    }
}

/// Every host the plugin may call.
pub(crate) fn hosts() -> impl Iterator<Item = String> {
    let regions = REGIONS.iter().map(|name| Region(name));
    regions.flat_map(|region| [region.mail_host(), region.topic_host()])
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use super::*;

    #[test]
    fn a_region_is_one_of_the_list_and_never_what_was_typed() {
        let found = Region::find("EU-West-1").expect("a region");
        assert_eq!(found.mail_host(), "email.eu-west-1.amazonaws.com");
        assert_eq!(found.number_domain(), "eu-west-1.amazonses.com");
        let first = Region::find("us-east-1").expect("a region");
        assert_eq!(first.number_domain(), "email.amazonses.com");
        for wrong in ["", "eu-west-9", "eu-west-1.evil.test/", "eu-west-1 "] {
            assert_eq!(Region::find(wrong), None, "{wrong}");
        }
    }

    #[test]
    fn each_region_has_two_hosts() {
        let hosts: BTreeSet<String> = hosts().collect();
        assert_eq!(hosts.len(), 2 * REGIONS.len());
        assert!(hosts.iter().all(|host| host.ends_with(".amazonaws.com")));
    }
}
