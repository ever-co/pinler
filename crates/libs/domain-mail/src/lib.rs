// SPDX-License-Identifier: Apache-2.0
//! Whether a domain is fit to send mail, from its text records: the servers that may send for it (SPF), the key that
//! signs its mail (DKIM), the rule for mail that fails the checks (DMARC), and whether they belong to the address that
//! writes.
//!
//! It asks no name server. Whoever uses it asks for the records and hands over the [`Answer`].
//!
//! ```
//! use ever_pinler_domain_mail::{Answer, State, spf};
//!
//! let answer = Answer::Records(vec!["v=spf1 include:_spf.example.com ~all".to_owned()]);
//! let found = spf(&answer, Some("v=spf1 include:mail.example.net ~all"));
//! assert_eq!(found.state, State::Other);
//! assert_eq!(found.problems, ["The SPF record does not name include:mail.example.net."]);
//! ```

mod dkim;
mod dmarc;
mod spf;
mod together;

pub use dkim::{dkim, dkim_place, is_selector};
pub use dmarc::{Policy, dmarc, dmarc_places, first_dmarc_record};
pub use spf::{Lookups, joined_spf, spf};
pub use together::{Match, belong_together};

/// More records of one name, and longer ones, are not looked at.
const MOST_RECORDS: usize = 100;
const LONGEST_RECORD: usize = 8192;

/// What a name server said about the text records of a name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Answer {
    /// The texts, none of them when the name has other records only.
    Records(Vec<String>),
    /// The name does not exist.
    NoName,
    /// The name server could not be reached or refused to say.
    NoAnswer,
}

/// How a record stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum State {
    /// It stands there as wanted.
    Found,
    /// Nothing stands there.
    Missing,
    /// Something stands there that is not what is wanted, or that no receiver can use.
    Other,
    /// Nothing is known, because no name server answered.
    NotChecked,
}

/// What was found out about one record.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Finding {
    /// How the record stands.
    pub state: State,
    /// The record itself, when there is exactly one that receivers read.
    pub record: Option<String>,
    /// What to fix, in sentences. A record can be found and still have some.
    pub problems: Vec<String>,
}

impl Finding {
    fn new(state: State, record: Option<&str>, problems: Vec<String>) -> Self {
        let record = record.map(str::to_owned);
        Self {
            state,
            record,
            problems,
        }
    }

    fn one(state: State, problem: &str) -> Self {
        Self::new(state, None, vec![problem.to_owned()])
    }

    fn not_checked(place: &str) -> Self {
        let problem =
            format!("No name server answered for {place}, so nothing is known about this record.");
        Self::one(State::NotChecked, &problem)
    }
}

impl Answer {
    /// The texts without the space around them. Nothing when nobody answered.
    fn texts(&self) -> Option<Vec<&str>> {
        let records = match self {
            Self::Records(records) => records.as_slice(),
            Self::NoName => &[],
            Self::NoAnswer => return None,
        };
        let records = records
            .iter()
            .take(MOST_RECORDS)
            .map(|record| record.trim());
        Some(
            records
                .filter(|record| record.len() <= LONGEST_RECORD)
                .collect(),
        )
    }

    /// The records that start with this version tag, as receivers read them: the tag in any case, then a space, a
    /// semicolon or the end.
    fn starting(&self, tag: &str) -> Option<Vec<&str>> {
        let starts = |record: &&str| {
            let head = record.get(..tag.len()).unwrap_or_default();
            let rest = record.get(tag.len()..).unwrap_or_default();
            head.eq_ignore_ascii_case(tag) && (rest.is_empty() || rest.starts_with([' ', ';']))
        };
        Some(self.texts()?.into_iter().filter(starts).collect())
    }
}

/// The value of a tag in a list such as `v=DMARC1; p=none`.
fn tag<'a>(record: &'a str, name: &str) -> Option<&'a str> {
    let mut tags = record.split(';').filter_map(|tag| tag.split_once('='));
    let (_, value) = tags.find(|(tag, _)| tag.trim().eq_ignore_ascii_case(name))?;
    Some(value.trim())
}
