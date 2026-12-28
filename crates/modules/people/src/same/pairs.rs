// SPDX-License-Identifier: Apache-2.0
//! Which of these people or companies look like one. It reads no table and decides nothing.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use ever_pinler_audience_rule::compared;
use sea_orm::FromQueryResult;
use time::OffsetDateTime;
use uuid::Uuid;

use crate::tables::duplicate::Reason;

/// A page about more people than this is the page of a company or of a team, and says nothing about one of them.
const MOST_ON_A_PAGE: usize = 3;

/// A shorter number is an extension.
const SHORTEST_PHONE: usize = 7;

/// What is compared of one row of somebody.
#[derive(Debug, Clone, FromQueryResult)]
pub(super) struct PersonRow {
    pub(super) contact_id: Uuid,
    pub(super) merged_into: Option<Uuid>,
    pub(super) created_at: OffsetDateTime,
    pub(super) address: Option<String>,
    pub(super) host: Option<String>,
    pub(super) login: Option<String>,
    pub(super) link: Option<String>,
    pub(super) name_form: Option<String>,
    pub(super) last_name: Option<String>,
    pub(super) phone: Option<String>,
    pub(super) company: Option<String>,
    pub(super) company_id: Option<Uuid>,
}

/// What is compared of one company.
#[derive(Debug, Clone, FromQueryResult)]
pub(super) struct CompanyRow {
    pub(super) id: Uuid,
    pub(super) created_at: OffsetDateTime,
    pub(super) form: Option<String>,
    pub(super) belongs_to: Option<Uuid>,
}

/// Two ids, the smaller one first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(super) struct Pair {
    pub(super) one: Uuid,
    pub(super) other: Uuid,
}

impl Pair {
    pub(super) fn of(first: Uuid, second: Uuid) -> Self {
        Self {
            one: first.min(second),
            other: first.max(second),
        }
    }
}

/// Why a pair is proposed.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(super) struct Why {
    pub(super) reasons: BTreeSet<Reason>,
    pub(super) sure: bool,
}

/// Somebody who can be proposed.
#[derive(Debug, Clone)]
struct Known {
    since: OffsetDateTime,
    name: Option<String>,
    belongs_to: Option<Uuid>,
}

/// Everybody who was read so far, by what two of them can have in common.
#[derive(Debug, Default)]
pub(super) struct Compared {
    known: HashMap<Uuid, Known>,
    /// To whom an id leads that is not their first one.
    leads: HashMap<Uuid, Uuid>,
    alike: HashMap<(Reason, String), Vec<Uuid>>,
}

/// The mailbox behind an address. What stands behind a plus sorts the mail of one person.
fn mailbox(address: &str) -> Option<String> {
    let (name, site) = address.split_once('@')?;
    let name = name.split('+').next().filter(|name| !name.is_empty())?;
    Some(format!("{name}@{site}"))
}

/// The digits of a phone number, however it is written.
fn digits(phone: &str) -> Option<String> {
    let digits: String = phone.chars().filter(char::is_ascii_digit).collect();
    let digits = digits.strip_prefix("00").unwrap_or(&digits);
    (digits.len() >= SHORTEST_PHONE).then(|| digits.to_owned())
}

/// Whether one word of a name can be the other: the same one, or its first letter.
fn is_word(short: &str, long: &str) -> bool {
    let mut letters = short.trim_end_matches('.').chars();
    match (letters.next(), letters.next()) {
        (Some(first), None) => long.starts_with(first),
        _ => short == long,
    }
}

/// Whether two names can be the name of one person: everything the shorter one says is in the longer one.
fn can_be_one(name: &str, other: &str) -> bool {
    let words = |name: &str| name.split(' ').map(str::to_owned).collect::<Vec<String>>();
    let (first, second) = (words(name), words(other));
    let (short, long) = if first.len() <= second.len() {
        (first, second)
    } else {
        (second, first)
    };
    let is_there = |word: &String| {
        let mut long = long.iter();
        long.any(|other| is_word(word, other) || is_word(other, word))
    };
    short.iter().all(is_there)
}

impl Compared {
    fn add(&mut self, reason: Reason, what: impl Into<String>, id: Uuid) {
        self.alike
            .entry((reason, what.into()))
            .or_default()
            .push(id);
    }

    /// Takes in a row of somebody. A row that leads to somebody else counts for them.
    pub(super) fn person(&mut self, row: PersonRow) {
        let id = row.merged_into.unwrap_or(row.contact_id);
        if let Some(mailbox) = row.address.as_deref().and_then(mailbox) {
            self.add(Reason::Mailbox, mailbox, id);
        }
        if let (Some(host), Some(login)) = (&row.host, &row.login) {
            self.add(Reason::Login, compared(&format!("{host} {login}")), id);
        }
        if let Some(link) = &row.link {
            self.add(Reason::Page, link.trim_end_matches('/'), id);
        }
        if row.merged_into.is_some() {
            self.leads.insert(row.contact_id, id);
            return;
        }
        // One name says little: many people at one company are called Ana.
        let full_name = row.name_form.as_deref().filter(|name| name.contains(' '));
        if let Some(name) = full_name {
            if let Some(company) = row.company_id {
                self.add(Reason::NameAndCompany, format!("{company} {name}"), id);
            }
            if let Some(company) = &row.company {
                let there = format!("{}\n{name}", compared(company));
                self.add(Reason::NameAndCompany, there, id);
            }
        }
        if let (Some(phone), Some(family)) = (&row.phone, &row.last_name)
            && let Some(digits) = digits(phone)
        {
            let there = format!("{digits} {}", compared(family));
            self.add(Reason::PhoneAndFamilyName, there, id);
        }
        let known = Known {
            since: row.created_at,
            name: row.name_form,
            belongs_to: None,
        };
        self.known.insert(id, known);
    }

    pub(super) fn company(&mut self, row: CompanyRow) {
        if let Some(form) = row.form {
            self.add(Reason::Name, form, row.id);
        }
        let known = Known {
            since: row.created_at,
            name: None,
            belongs_to: row.belongs_to,
        };
        self.known.insert(row.id, known);
    }

    /// The pair two ids are by now, when each of them leads to somebody.
    fn led(&self, pair: Pair) -> Pair {
        let to = |id: Uuid| self.leads.get(&id).copied().unwrap_or(id);
        Pair::of(to(pair.one), to(pair.other))
    }

    /// The pairs to propose. Of many who are alike each one is proposed with the first one the project knew, and not with
    /// all the others. Where somebody said that these two are different, it is the next one.
    pub(super) fn pairs(self, different: &BTreeSet<Pair>) -> BTreeMap<Pair, Why> {
        let different: BTreeSet<Pair> = different.iter().map(|pair| self.led(*pair)).collect();
        let mut pairs: BTreeMap<Pair, Why> = BTreeMap::new();
        for ((reason, _), ids) in &self.alike {
            let since = |id: &Uuid| self.known.get(id).map(|known| (known.since, *id));
            let ids: BTreeSet<(OffsetDateTime, Uuid)> = ids.iter().filter_map(since).collect();
            if *reason == Reason::Page && ids.len() > MOST_ON_A_PAGE {
                continue;
            }
            for (_, id) in &ids {
                let earlier = ids.iter().take_while(|(_, first)| first != id);
                let mut earlier = earlier.map(|(_, first)| Pair::of(*first, *id));
                if let Some(pair) = earlier.find(|pair| !different.contains(pair)) {
                    pairs.entry(pair).or_default().reasons.insert(*reason);
                }
            }
        }
        pairs.retain(|pair, why| self.weigh(*pair, why));
        pairs
    }

    /// Says how sure a pair is, and whether it is one at all.
    fn weigh(&self, pair: Pair, why: &mut Why) -> bool {
        let (Some(one), Some(other)) = (self.known.get(&pair.one), self.known.get(&pair.other))
        else {
            return false;
        };
        // A part of a company often has its name.
        if one.belongs_to == Some(pair.other) || other.belongs_to == Some(pair.one) {
            return false;
        }
        let names = one.name.as_deref().zip(other.name.as_deref());
        let can_be_one = names.is_none_or(|(one, other)| can_be_one(one, other));
        why.sure = can_be_one && why.reasons.iter().any(|reason| reason.is_sure());
        true
    }
}
