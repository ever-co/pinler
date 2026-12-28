// SPDX-License-Identifier: Apache-2.0
//! The fields of an account.

use ever_pinler_core::contract::{Answer, CallError};
use ever_pinler_mail_sender_api::failure::{codes, failed};
use ever_pinler_mail_service::{filled, key};
use ever_pinler_plugin_api::host::HostHandle;

use crate::fields;
use crate::refusals::REFUSALS;
use crate::regions::Region;

const NO_REGION: &str = "Write the region of your account at Amazon SES, such as eu-west-1.";
const NO_TOPIC: &str = "The topic is its ARN at Amazon SNS, such as arn:aws:sns:eu-west-1:123456789012:reports. Copy it from the page of the topic.";

/// What a call needs.
pub(crate) struct Account<'a> {
    pub(crate) region: Region,
    pub(crate) key_id: &'a str,
    pub(crate) secret: &'a str,
}

/// The topic the reports come through.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Topic {
    /// Its address, as Amazon writes it.
    pub(crate) arn: String,
    pub(crate) region: Region,
}

/// Reads the fields a call needs. The errors never repeat what was typed.
pub(crate) fn read(host: &HostHandle) -> Answer<Account<'_>> {
    let region = filled(host, fields::REGION).and_then(Region::find);
    let no_region = || failed(codes::SERVER_NOT_USABLE, "Amazon SES: no region").person(NO_REGION);
    Ok(Account {
        region: region.ok_or_else(no_region)?,
        key_id: key(host, REFUSALS.service, fields::KEY_ID)?,
        secret: key(host, REFUSALS.service, fields::SECRET)?,
    })
}

/// The topic of the account. None without one, and an error for a text that is none.
pub(crate) fn topic(host: &HostHandle) -> Answer<Option<Topic>> {
    let Some(typed) = filled(host, fields::TOPIC) else {
        return Ok(None);
    };
    let wrong = || CallError::halt("not_complete", "the topic has another form").person(NO_TOPIC);
    Topic::parse(typed).map(Some).ok_or_else(wrong)
}

impl Topic {
    /// Reads `arn:aws:sns:<region>:<account>:<name>`.
    fn parse(typed: &str) -> Option<Self> {
        let parts: Vec<&str> = typed.split(':').collect();
        let ["arn", partition, "sns", region, account, name] = parts.as_slice() else {
            return None;
        };
        let is_digit = |byte: u8| byte.is_ascii_digit();
        let is_name = |byte: u8| byte.is_ascii_alphanumeric() || b"-_".contains(&byte);
        let is_whole = ["aws", "aws-us-gov"].contains(partition)
            && account.len() == 12
            && account.bytes().all(is_digit)
            && !name.is_empty()
            && name.bytes().all(is_name);
        let region = Region::find(region).filter(|found| found.as_str() == *region)?;
        is_whole.then(|| Self {
            arn: typed.to_owned(),
            region,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_topic_is_its_whole_address() {
        let good = "arn:aws:sns:eu-west-1:123456789012:reports_1";
        let topic = Topic::parse(good).expect("a topic");
        assert_eq!(topic.arn, good);
        assert_eq!(topic.region.topic_host(), "sns.eu-west-1.amazonaws.com");
        assert!(Topic::parse("arn:aws-us-gov:sns:us-gov-west-1:123456789012:r").is_some());
        for wrong in [
            "reports",
            "arn:aws:sqs:eu-west-1:123456789012:reports",
            "arn:aws:sns:eu-west-9:123456789012:reports",
            "arn:aws:sns:EU-WEST-1:123456789012:reports",
            "arn:aws:sns:eu-west-1:12345678901:reports",
            "arn:aws:sns:eu-west-1:123456789012:",
            "arn:aws:sns:eu-west-1:123456789012:reports:7f3c",
            "arn:evil:sns:eu-west-1:123456789012:reports",
        ] {
            assert_eq!(Topic::parse(wrong), None, "{wrong}");
        }
    }
}
