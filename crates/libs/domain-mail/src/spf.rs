// SPDX-License-Identifier: Apache-2.0
//! The record that names the servers which may send for a domain (RFC 7208).

use std::collections::VecDeque;

use crate::{Answer, Finding, State};

/// The most lookups a receiver makes for one record, with those of the records it includes.
const MOST_LOOKUPS: usize = 10;
const TAG: &str = "v=spf1";

/// Reads the record of a domain. With a wanted record, such as a mail service gives it, everything that one names has
/// to stand in the record of the domain.
pub fn spf(answer: &Answer, wanted: Option<&str>) -> Finding {
    let Some(found) = answer.starting(TAG) else {
        return Finding::not_checked("the domain");
    };
    let record = match found.as_slice() {
        [] => {
            let problem =
                "No SPF record: receivers cannot tell which servers may send for the domain.";
            return Finding::one(State::Missing, problem);
        }
        [record] => *record,
        _ => {
            let problem =
                "More than one SPF record: receivers treat that as an error. Join them into one.";
            return Finding::one(State::Other, problem);
        }
    };
    let mut problems = problems(record);
    let lacking = lacking(record, wanted.unwrap_or_default());
    let state = if lacking.is_empty() {
        State::Found
    } else {
        State::Other
    };
    problems.extend(
        lacking
            .iter()
            .map(|term| format!("The SPF record does not name {term}.")),
    );
    Finding::new(state, Some(record), problems)
}

/// The record a domain needs so that everything stands in it: the one it has, with what the wanted one names beside.
/// Two records would be an error, so nobody can add the wanted one as it is.
pub fn joined_spf(record: &str, wanted: &str) -> String {
    let lacking = lacking(record, wanted);
    let mut terms: Vec<&str> = record.split_whitespace().collect();
    // Receivers read from the left and stop at `all`.
    let end = terms
        .iter()
        .position(|term| is_all(term) || mechanism(term).eq_ignore_ascii_case("redirect"));
    let end = end.unwrap_or(terms.len());
    terms.splice(end..end, lacking);
    terms.join(" ")
}

fn problems(record: &str) -> Vec<String> {
    let record = record.to_ascii_lowercase();
    let terms: Vec<&str> = record.split_whitespace().skip(1).collect();
    let mut problems = Vec::new();
    let ending = terms.iter().find(|term| is_all(term));
    match ending {
        Some(&("all" | "+all")) => {
            problems.push(
                "The SPF record ends in +all, so any server may send for the domain.".to_owned(),
            );
        }
        Some(&"?all") => {
            problems.push(
                "The SPF record ends in ?all, so it says nothing about other servers.".to_owned(),
            );
        }
        None if !terms.iter().any(|term| term.starts_with("redirect=")) => {
            problems.push(
                "The SPF record has no all at its end, so other servers are not refused."
                    .to_owned(),
            );
        }
        _ => {}
    }
    let lookups = terms.iter().filter(|term| needs_lookup(term)).count();
    if lookups > MOST_LOOKUPS {
        problems.push(format!(
            "The SPF record asks for {lookups} lookups at its first level; receivers stop at {MOST_LOOKUPS}."
        ));
    }
    if terms.iter().any(|term| mechanism(term) == "ptr") {
        problems
            .push("The SPF record uses ptr, which receivers are asked not to rely on.".to_owned());
    }
    problems
}

/// The terms of the wanted record that the other one does not have. How it ends is the affair of the domain.
fn lacking<'a>(record: &str, wanted: &'a str) -> Vec<&'a str> {
    let bare = |term: &str| term.trim_start_matches('+').to_ascii_lowercase();
    let present: Vec<String> = record.split_whitespace().map(bare).collect();
    let wanted = wanted
        .split_whitespace()
        .filter(|term| !term.eq_ignore_ascii_case(TAG) && !is_all(term));
    wanted
        .filter(|term| !present.contains(&bare(term)))
        .collect()
}

fn is_all(term: &str) -> bool {
    term.trim_start_matches(['+', '-', '~', '?'])
        .eq_ignore_ascii_case("all")
}

/// The name of a term without its qualifier and its value.
fn mechanism(term: &str) -> &str {
    let term = term.trim_start_matches(['+', '-', '~', '?']);
    let end = term.find([':', '/', '=']).unwrap_or(term.len());
    term.get(..end).unwrap_or(term)
}

fn needs_lookup(term: &str) -> bool {
    matches!(
        mechanism(term),
        "include" | "a" | "mx" | "ptr" | "exists" | "redirect"
    )
}

/// Counts the lookups of a record with those of the records it includes.
///
/// It names one record after the other to ask for, never more than ten:
///
/// ```
/// use ever_pinler_domain_mail::{Answer, Lookups};
///
/// let mut lookups = Lookups::of("v=spf1 include:_spf.example.com mx -all");
/// assert_eq!(lookups.next(), Some("_spf.example.com"));
/// lookups.give(&Answer::Records(vec!["v=spf1 a:mail.example.com -all".to_owned()]));
/// assert_eq!(lookups.next(), None);
/// assert_eq!((lookups.count(), lookups.problems()), (3, &[][..]));
/// ```
#[derive(Debug, Clone)]
pub struct Lookups {
    count: usize,
    waiting: VecDeque<String>,
    problems: Vec<String>,
}

impl Lookups {
    /// Begins with the record of a domain.
    pub fn of(record: &str) -> Self {
        let mut lookups = Self {
            count: 0,
            waiting: VecDeque::new(),
            problems: Vec::new(),
        };
        lookups.read(record);
        lookups
    }

    /// The name whose text records are needed next. Nothing when all is counted, or when it is too many already.
    pub fn next(&self) -> Option<&str> {
        self.waiting.front().map(String::as_str)
    }

    /// Takes the answer for the name that [`Self::next`] gives.
    pub fn give(&mut self, answer: &Answer) {
        let Some(name) = self.waiting.pop_front() else {
            return;
        };
        let found = answer.starting(TAG);
        match found.as_deref() {
            None => self.problems.push(format!(
                "No name server answered for {name}, so the lookups behind it are not counted."
            )),
            Some([record]) => self.read(record),
            Some(_) => self.problems.push(format!(
                "The SPF record includes {name}, which has no single SPF record: receivers treat that as an error."
            )),
        }
    }

    /// The lookups found so far.
    pub fn count(&self) -> usize {
        self.count
    }

    /// What to fix, in sentences.
    pub fn problems(&self) -> &[String] {
        &self.problems
    }

    fn read(&mut self, record: &str) {
        let record = record.to_ascii_lowercase();
        let terms: Vec<&str> = record.split_whitespace().skip(1).collect();
        // A redirect counts only where nothing else ends the record.
        let ends = terms.iter().any(|term| is_all(term));
        let counts = |term: &&&str| needs_lookup(term) && !(ends && mechanism(term) == "redirect");
        for term in terms.iter().filter(counts) {
            self.count += 1;
            let is_record = matches!(mechanism(term), "include" | "redirect");
            let name = term.split_once([':', '=']).map_or_default(|(_, name)| name);
            // A name with a placeholder is another one for each mail.
            if is_record && !name.is_empty() && !name.contains('%') {
                self.waiting.push_back(name.to_owned());
            }
        }
        if self.count > MOST_LOOKUPS {
            self.waiting.clear();
            self.problems.push(format!(
                "The SPF record needs more than {MOST_LOOKUPS} lookups with the records it includes; receivers stop there."
            ));
        }
    }
}
