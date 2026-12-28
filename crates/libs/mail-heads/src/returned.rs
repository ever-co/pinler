// SPDX-License-Identifier: Apache-2.0
//! Which addresses a delivery report names, and why the mail did not reach them.

use mail_parser::{Message, MessageParser, MessagePart, PartKind};

use crate::{Automatic, Facts, TakenInBy, numbers};

/// A report puts what counts in front of the mail that came back, so the rest is not read.
const LARGEST_REPORT: usize = 2 * 1024 * 1024;
/// Part of a report with the fields of each address.
const LARGEST_STATUS: usize = 256 * 1024;
/// We write to one person at a time, so more addresses are not about a mail of ours.
const MOST_ADDRESSES: usize = 50;
const LONGEST_ADDRESS: usize = 320;
/// Codes for an address that does not exist or takes no mail (RFC 3463). The other codes of this class speak of a full
/// mailbox, a text, a rule or a server, and say nothing about the address. Many servers use 5.1.0 for a refused sender.
const FOR_GOOD: [&str; 7] = [
    "5.1.1", "5.1.2", "5.1.3", "5.1.6", "5.1.10", "5.2.1", "5.4.4",
];

/// One address that a mail did not reach.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Returned {
    /// The address the mail was written to, as the report has it.
    pub address: String,
    /// `5.1.1`, or `550` where the server gave no more.
    pub code: Option<String>,
    /// Whether the address can be written to again.
    pub outcome: Outcome,
    /// `<left@right>`, the number of the mail that came back.
    pub number: Option<String>,
}

/// What becomes of the address.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Outcome {
    /// The address does not exist or takes no mail.
    ForGood,
    /// The server gave up, for a reason that can pass.
    ForNow,
    /// A warning: the server goes on trying.
    StillTrying,
}

/// Reads a delivery report. A mail without the marks of one gives nothing.
pub fn returned(mail: &[u8]) -> Vec<Returned> {
    let mail = mail.get(..LARGEST_REPORT).unwrap_or(mail);
    let facts = Facts::of_mail(mail, TakenInBy::Unknown);
    if facts.automatic != Some(Automatic::DeliveryReport) {
        return Vec::new();
    }
    let parser = MessageParser::new().max_depth(8).max_parts(50);
    let Some(report) = parser.max_encoded_nesting(1).parse(mail) else {
        return Vec::new();
    };
    let Some(status) = report.parts().find(is_status) else {
        return Vec::new();
    };
    let status = status.decoded();
    let status = status.get(..LARGEST_STATUS).unwrap_or(&status);
    let groups = groups(&String::from_utf8_lossy(status));
    let named = |name| {
        groups
            .iter()
            .find_map(|group| group.get(name))
            .and_then(numbers::first)
    };
    let number = returned_number(&report)
        .or_else(|| named("x-original-message-id"))
        .or_else(|| facts.answers.first().cloned());
    let with_number = |found: Returned| Returned {
        number: number.clone(),
        ..found
    };
    let found = groups.iter().filter_map(Group::returned);
    found.take(MOST_ADDRESSES).map(with_number).collect()
}

fn is_status(part: &MessagePart<'_>) -> bool {
    part.is_content_type("message", "delivery-status")
        || part.is_content_type("message", "global-delivery-status")
}

/// The number of the mail in the report, of which often only the heads came back.
fn returned_number(report: &Message<'_>) -> Option<String> {
    report.parts().find_map(|part| {
        if let PartKind::Message(mail) = part.kind() {
            return mail
                .message_id()
                .map(|number| format!("<{number}>"))
                .as_deref()
                .and_then(numbers::first);
        }
        let is_heads = part.is_content_type("text", "rfc822-headers")
            || part.is_content_type("message", "global-headers");
        is_heads
            .then(|| Facts::of_mail(&part.decoded(), TakenInBy::Unknown).number)
            .flatten()
    })
}

/// The fields of one address, or those of the whole report.
#[derive(Default)]
struct Group(Vec<(String, String)>);

impl Group {
    fn get(&self, name: &str) -> Option<&str> {
        let field = self.0.iter().find(|(field, _)| field == name);
        field.map(|(_, value)| value.as_str())
    }

    fn returned(&self) -> Option<Returned> {
        // A server that forwards names both, and we know only the one we wrote to.
        let address = ["original-recipient", "final-recipient"]
            .into_iter()
            .find_map(|name| address(self.get(name)?))?;
        let code = self.code();
        let class = code.as_deref().and_then(|code| code.chars().next());
        let action = self
            .get("action")
            .map(|action| action.split(' ').next().unwrap_or_default());
        let action = action.unwrap_or_default().to_ascii_lowercase();
        let outcome = match (action.as_str(), class) {
            ("delivered" | "relayed" | "expanded", _) | ("", None | Some('2')) => return None,
            ("delayed", _) => Outcome::StillTrying,
            _ if code.as_deref().is_some_and(|code| FOR_GOOD.contains(&code)) => Outcome::ForGood,
            _ => Outcome::ForNow,
        };
        Some(Returned {
            address,
            code,
            outcome,
            number: None,
        })
    }

    /// The code of the report. Where that says nothing in particular, the one in the answer of the other server.
    fn code(&self) -> Option<String> {
        let status = self.get("status").and_then(exact_code);
        if let Some(status) = status.as_deref().filter(|status| !status.ends_with(".0.0")) {
            return Some(status.to_owned());
        }
        let answer = self.get("diagnostic-code").unwrap_or_default();
        exact_code(answer).or(status).or_else(|| short_code(answer))
    }
}

fn address(field: &str) -> Option<String> {
    let (kind, address) = field.split_once(';')?;
    let is_mail = ["rfc822", "utf-8"]
        .iter()
        .any(|known| kind.trim().eq_ignore_ascii_case(known));
    let address = address.trim();
    let address = address.strip_prefix('<').unwrap_or(address);
    let address = address.strip_suffix('>').unwrap_or(address);
    let is_address = address.contains('@')
        && address.len() <= LONGEST_ADDRESS
        && !address.contains(|sign: char| sign.is_whitespace() || sign.is_control());
    (is_mail && is_address).then(|| address.to_owned())
}

/// `5.1.1` in a text. An address of a computer has four numbers and is none.
fn exact_code(text: &str) -> Option<String> {
    let is_code = |word: &&str| {
        let numbers: Vec<_> = word.split('.').collect();
        let is_short = numbers.iter().all(|number| (1..=3).contains(&number.len()));
        numbers.len() == 3 && is_short && matches!(numbers[0], "2" | "4" | "5")
    };
    digits(text).find(is_code).map(str::to_owned)
}

/// `550` in a text.
fn short_code(text: &str) -> Option<String> {
    let is_code =
        |word: &&str| word.len() == 3 && word.starts_with(['4', '5']) && !word.contains('.');
    digits(text).find(is_code).map(str::to_owned)
}

fn digits(text: &str) -> impl Iterator<Item = &str> {
    let words = text.split(|sign: char| !sign.is_ascii_digit() && sign != '.');
    words.map(|word| word.trim_matches('.'))
}

/// Fields stand on lines, those of one address together, with an empty line between two addresses.
fn groups(status: &str) -> Vec<Group> {
    let mut groups = vec![Group::default()];
    for line in status.lines() {
        let Some(group) = groups.last_mut() else {
            break;
        };
        if line.trim().is_empty() {
            groups.push(Group::default());
        } else if line.starts_with([' ', '\t']) {
            if let Some((_, value)) = group.0.last_mut() {
                value.push(' ');
                value.push_str(line.trim());
            }
        } else if let Some((name, value)) = line.split_once(':') {
            group
                .0
                .push((name.trim().to_ascii_lowercase(), value.trim().to_owned()));
        }
    }
    groups
}
