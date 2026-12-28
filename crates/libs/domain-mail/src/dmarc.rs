// SPDX-License-Identifier: Apache-2.0
//! The rule for mail that fails the checks (RFC 7489).

use crate::{Answer, Finding, Match, State, tag};

const TAG: &str = "v=DMARC1";
/// Names of a domain that are asked for a rule, its own among them.
const MOST_PLACES: usize = 7;

/// The rule that receivers follow for a domain.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Policy {
    /// The record, and what to fix.
    pub finding: Finding,
    /// The domain the record belongs to: the asked one or one above it.
    pub domain: Option<String>,
    /// How closely the domain of the key has to match the one of the address.
    pub dkim: Match,
    /// How closely the domain for returned mail has to match the one of the address.
    pub spf: Match,
}

/// The names to ask for the rule of a domain: its own, then those of the domains above it, which speak for it as long
/// as it has none. The first one with a rule settles it, so the others need not be asked.
pub fn dmarc_places(domain: &str) -> Vec<String> {
    let mut domains = vec![domain];
    let mut above = domain;
    while let Some((_, parent)) = above.split_once('.') {
        if !parent.contains('.') {
            break;
        }
        domains.push(parent);
        above = parent;
    }
    // Of a very long name the domains in the middle are left out, as receivers do.
    if domains.len() > MOST_PLACES {
        domains.drain(1..=domains.len() - MOST_PLACES);
    }
    domains.into_iter().map(place).collect()
}

/// The record for a domain without a rule. It asks for reports and changes nothing for the mail.
pub fn first_dmarc_record(reports_to: &str) -> String {
    format!("{TAG}; p=none; rua=mailto:{reports_to}")
}

/// Reads the answers for the names of [`dmarc_places`], in their order. Answers after the first rule can be left out.
pub fn dmarc(domain: &str, answers: &[Answer]) -> Policy {
    for (place, answer) in dmarc_places(domain).iter().zip(answers) {
        let Some(found) = answer.starting(TAG) else {
            return Policy::without(Finding::not_checked(place));
        };
        match found.as_slice() {
            [] => {}
            [record] => return Policy::read(domain, place, record),
            _ => {
                let problem = "More than one DMARC record: receivers ignore them all.";
                return Policy::without(Finding::one(State::Other, problem));
            }
        }
    }
    let problem = "No DMARC record: receivers get no rule for mail that fails the checks.";
    Policy::without(Finding::one(State::Missing, problem))
}

fn place(domain: &str) -> String {
    format!("_dmarc.{domain}")
}

impl Policy {
    fn without(finding: Finding) -> Self {
        Self {
            finding,
            domain: None,
            dkim: Match::Relaxed,
            spf: Match::Relaxed,
        }
    }

    fn read(domain: &str, place: &str, record: &str) -> Self {
        let owner = place.strip_prefix("_dmarc.").unwrap_or(place);
        // A record can have a rule of its own for the domains below it.
        let below = if owner == domain {
            None
        } else {
            tag(record, "sp")
        };
        let (name, rule) = below.map_or_else(|| ("p", tag(record, "p")), |rule| ("sp", Some(rule)));
        let mut problems = Vec::new();
        let mut state = State::Found;
        match rule.map(str::to_ascii_lowercase).as_deref() {
            None => {
                state = State::Other;
                problems
                    .push("The DMARC record has no p= rule, so receivers ignore it.".to_owned());
            }
            Some("none") => problems.push(format!(
                "The DMARC rule is {name}=none: mail that fails the checks is still delivered."
            )),
            Some(_) => {}
        }
        if tag(record, "rua").is_none() {
            let problem =
                "The DMARC record asks for no reports (rua=), so nobody learns of failing mail.";
            problems.push(problem.to_owned());
        }
        let how = |name| match tag(record, name) {
            Some(value) if value.eq_ignore_ascii_case("s") => Match::Strict,
            _ => Match::Relaxed,
        };
        // A registry can give a rule for all domains it sells. Those have nothing to do with each other.
        let is_registry = tag(record, "psd").is_some_and(|value| value.eq_ignore_ascii_case("y"));
        Self {
            finding: Finding::new(state, Some(record), problems),
            domain: (!is_registry).then(|| owner.to_owned()),
            dkim: how("adkim"),
            spf: how("aspf"),
        }
    }
}
