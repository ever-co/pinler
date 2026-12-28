// SPDX-License-Identifier: Apache-2.0
//! Which two are proposed as one, and why. Everybody in it is made up.

use std::collections::BTreeSet;

use ever_pinler_audience_rule::compared;
use ever_pinler_test_utils::TEST_NOW;
use time::Duration;
use uuid::Uuid;

use super::pairs::{CompanyRow, Compared, Pair, PersonRow, Why};
use crate::tables::duplicate::Reason;

/// Somebody, as far as they are compared.
#[derive(Debug, Clone, Copy, Default)]
struct One {
    address: Option<&'static str>,
    login: Option<(&'static str, &'static str, &'static str)>,
    /// First and last name.
    name: (&'static str, &'static str),
    phone: Option<&'static str>,
    company: Option<&'static str>,
    works_at: Option<u128>,
}

const NOBODY: One = One {
    address: None,
    login: None,
    name: ("", ""),
    phone: None,
    company: None,
    works_at: None,
};

const fn at(address: &'static str) -> One {
    One {
        address: Some(address),
        ..NOBODY
    }
}

const fn called(first: &'static str, last: &'static str) -> One {
    One {
        name: (first, last),
        ..NOBODY
    }
}

const fn known_at(host: &'static str, login: &'static str, link: &'static str) -> One {
    One {
        login: Some((host, login, link)),
        ..NOBODY
    }
}

impl One {
    const fn named(self, first: &'static str, last: &'static str) -> Self {
        Self {
            name: (first, last),
            ..self
        }
    }

    const fn phone(self, phone: &'static str) -> Self {
        Self {
            phone: Some(phone),
            ..self
        }
    }

    const fn company(self, company: &'static str) -> Self {
        Self {
            company: Some(company),
            ..self
        }
    }

    const fn works_at(self, company: u128) -> Self {
        Self {
            works_at: Some(company),
            ..self
        }
    }

    fn row(self, id: u128) -> PersonRow {
        let text = |text: &str| (!text.is_empty()).then(|| text.to_owned());
        let (first, last) = self.name;
        let name = format!("{first} {last}");
        PersonRow {
            contact_id: Uuid::from_u128(id),
            merged_into: None,
            created_at: TEST_NOW + Duration::seconds(i64::try_from(id).expect("a small number")),
            address: self.address.map(str::to_owned),
            host: self.login.map(|(host, _, _)| host.to_owned()),
            login: self.login.map(|(_, login, _)| login.to_owned()),
            link: self.login.map(|(_, _, link)| link.to_owned()),
            name_form: text(name.trim()).map(|name| compared(&name)),
            last_name: text(last),
            phone: self.phone.map(str::to_owned),
            company: self.company.map(str::to_owned),
            company_id: self.works_at.map(Uuid::from_u128),
        }
    }
}

const fn code(login: &'static str, link: &'static str) -> One {
    known_at("code.example.com", login, link)
}

const ADA: &str = "https://code.example.com/ada";

/// What comes of two people: nothing, that they may be one, or that they are.
#[derive(Debug, Clone, Copy)]
enum Is {
    Two,
    Likely(&'static [Reason]),
    Sure(&'static [Reason]),
}

use Is::{Likely, Sure, Two};
use Reason::{Login, Mailbox, Name, NameAndCompany, Page, PhoneAndFamilyName};

/// Two people and what is said about them.
type Case = (One, One, Is);

const BY_ADDRESS: [Case; 12] = [
    (
        at("ines@example.com"),
        at("ines+news@example.com"),
        Sure(&[Mailbox]),
    ),
    (
        at("ines+a@example.com"),
        at("ines+b@example.com"),
        Sure(&[Mailbox]),
    ),
    (at("ines@example.com"), at("ines@example.org"), Two),
    (at("ines@example.com"), at("inesf@example.com"), Two),
    (at("+news@example.com"), at("+shop@example.com"), Two),
    (at("info@example.com"), at("sales@example.com"), Two),
    (
        at("ines@example.com").named("Ines", "Ferrer"),
        at("ines+shop@example.com").named("Ines", ""),
        Sure(&[Mailbox]),
    ),
    (
        at("ines@example.com").named("Ines", "Ferrer"),
        at("ines+shop@example.com").named("I.", "Ferrer"),
        Sure(&[Mailbox]),
    ),
    // One mailbox for two people. Somebody has to say whether they are one.
    (
        at("shop+ines@example.com").named("Ines", "Ferrer"),
        at("shop+mia@example.com").named("Mia", "Berg"),
        Likely(&[Mailbox]),
    ),
    (
        at("family+ines@example.com").named("Ines", "Ferrer"),
        at("family+luis@example.com").named("Luis", "Ferrer"),
        Likely(&[Mailbox]),
    ),
    // Without an address nobody is compared by one.
    (NOBODY, NOBODY, Two),
    (called("Ines", "Ferrer"), at("ines@example.com"), Two),
];

const BY_LOGIN: [Case; 8] = [
    (
        code("ada", ADA),
        code("Ada", "https://code.example.com/Ada"),
        Sure(&[Login]),
    ),
    (
        code("ada", ADA),
        known_at("forum.example.com", "ada", "https://forum.example.com/ada"),
        Two,
    ),
    (code("ada", ADA), code("adal", ADA), Sure(&[Page])),
    (
        code("ada", "https://code.example.com/ada/"),
        code("adal", ADA),
        Sure(&[Page]),
    ),
    (code("ada", ADA), code("Ada", ADA), Sure(&[Login, Page])),
    (
        code("ada", ADA),
        code("mia", "https://code.example.com/mia"),
        Two,
    ),
    (
        code("ada", ADA).named("Ada", "Lund"),
        code("adal", ADA).named("Tom", "Berg"),
        Likely(&[Page]),
    ),
    (code("ada", ADA), at("ada@example.com"), Two),
];

const BY_NAME: [Case; 12] = [
    (
        called("Ines", "Ferrer").company("Birch Boats"),
        called("Ines", "Ferrer").company("Birch Boats"),
        Likely(&[NameAndCompany]),
    ),
    (
        called("Ines", "Ferrer").company("Birch Boats"),
        called("INES", " ferrer").company("birch  boats"),
        Likely(&[NameAndCompany]),
    ),
    (
        called("Ines", "Ferrer").works_at(5),
        called("Ines", "Ferrer").works_at(5),
        Likely(&[NameAndCompany]),
    ),
    // The company of one is known, the other one only says its name.
    (
        called("Ines", "Ferrer").company("Birch Boats").works_at(5),
        called("Ines", "Ferrer").company("Birch Boats"),
        Likely(&[NameAndCompany]),
    ),
    (
        called("Ines", "Ferrer").works_at(5),
        called("Ines", "Ferrer").works_at(6),
        Two,
    ),
    (called("Ines", "Ferrer"), called("Ines", "Ferrer"), Two),
    (
        called("Ines", "Ferrer").company("Birch Boats"),
        called("Ines", "Ferrer").company("Cedar Tools"),
        Two,
    ),
    // Many people at one company are called Ana.
    (
        called("Ana", "").works_at(5),
        called("Ana", "").works_at(5),
        Two,
    ),
    (
        called("Ines", "Ferrer").works_at(5),
        called("I.", "Ferrer").works_at(5),
        Two,
    ),
    (
        called("José", "Ferrer").works_at(5),
        called("Jose", "Ferrer").works_at(5),
        Two,
    ),
    (
        called("José", "Ferrer").works_at(5),
        called("Jose\u{301}", "Ferrer").works_at(5),
        Likely(&[NameAndCompany]),
    ),
    (
        at("ines@example.com").named("Ines", "Ferrer").works_at(5),
        at("ines+shop@example.com")
            .named("Ines", "Ferrer")
            .works_at(5),
        Sure(&[Mailbox, NameAndCompany]),
    ),
];

const BY_PHONE: [Case; 8] = [
    (
        called("Ines", "Ferrer").phone("+34 555 010 020"),
        called("I.", "Ferrer").phone("0034-555-010-020"),
        Likely(&[PhoneAndFamilyName]),
    ),
    (
        called("Ines", "Ferrer").phone("+34 555 010 020"),
        called("Luis", "Ferrer").phone("+34555010020"),
        Likely(&[PhoneAndFamilyName]),
    ),
    // The phone at the desk of a company.
    (
        called("Ines", "Ferrer").phone("+34 555 010 020"),
        called("Mia", "Berg").phone("+34 555 010 020"),
        Two,
    ),
    (
        called("Ines", "Ferrer").phone("+34 555 010 020"),
        called("Ines", "Ferrer").phone("+34 555 010 021"),
        Two,
    ),
    (
        called("Ines", "Ferrer").phone("204"),
        called("Luis", "Ferrer").phone("204"),
        Two,
    ),
    (
        NOBODY.phone("+34 555 010 020"),
        NOBODY.phone("+34 555 010 020"),
        Two,
    ),
    (
        called("", "Ferrer").phone("+34 555 010 020"),
        called("Ines", "FERRER").phone("(+34) 555 010020"),
        Likely(&[PhoneAndFamilyName]),
    ),
    (
        at("ines@example.com")
            .named("Ines", "Ferrer")
            .phone("555 010 0200"),
        at("ines+shop@example.com")
            .named("Ines", "Ferrer")
            .phone("5550100200"),
        Sure(&[Mailbox, PhoneAndFamilyName]),
    ),
];

/// The pairs of these people, who are called 1, 2, 3 in the order in which the project came to know them.
fn pairs_of(people: &[One], different: &[(u128, u128)]) -> Vec<(u128, u128, Why)> {
    let mut read = Compared::default();
    for (id, one) in (1_u128..).zip(people) {
        read.person(one.row(id));
    }
    found(read, different)
}

fn pair(one: u128, other: u128) -> Pair {
    Pair::of(Uuid::from_u128(one), Uuid::from_u128(other))
}

fn found(read: Compared, different: &[(u128, u128)]) -> Vec<(u128, u128, Why)> {
    let different = different.iter().map(|(one, other)| pair(*one, *other));
    let pairs = read.pairs(&different.collect()).into_iter();
    pairs
        .map(|(pair, why)| (pair.one.as_u128(), pair.other.as_u128(), why))
        .collect()
}

/// The ids of these pairs.
fn ids(pairs: Vec<(u128, u128, Why)>) -> Vec<(u128, u128)> {
    pairs
        .into_iter()
        .map(|(one, other, _)| (one, other))
        .collect()
}

#[test]
fn forty_pairs_are_proposed_for_these_reasons_or_not_at_all() {
    let cases = BY_ADDRESS.into_iter().chain(BY_LOGIN);
    let cases: Vec<Case> = cases.chain(BY_NAME).chain(BY_PHONE).collect();
    assert_eq!(cases.len(), 40);
    for (one, other, is) in cases {
        let expected = match is {
            Two => vec![],
            Likely(reasons) | Sure(reasons) => {
                let reasons: BTreeSet<Reason> = reasons.iter().copied().collect();
                let sure = matches!(is, Sure(_));
                vec![(1, 2, Why { reasons, sure })]
            }
        };
        let found = pairs_of(&[one, other], &[]);
        assert_eq!(found, expected, "{one:?} and {other:?}");
        let found = pairs_of(&[other, one], &[]);
        assert_eq!(found, expected, "{other:?} and {one:?}");
    }
}

#[test]
fn of_many_who_are_alike_each_is_proposed_with_the_first_one() {
    let four = [
        at("ines@example.com"),
        at("ines+a@example.com"),
        at("ines+b@example.com"),
        at("ines+c@example.com"),
    ];
    assert_eq!(ids(pairs_of(&four, &[])), [(1, 2), (1, 3), (1, 4)]);
    // Whoever is different from the first one can still be the second one.
    let different = [(1, 3)];
    assert_eq!(ids(pairs_of(&four, &different)), [(1, 2), (1, 4), (2, 3)]);
    let all = [(1, 2), (1, 3), (2, 3), (1, 4), (2, 4), (3, 4)];
    assert_eq!(ids(pairs_of(&four, &all)), []);
}

#[test]
fn a_page_about_a_whole_team_says_nothing_about_two_of_it() {
    let team = "https://code.example.com/team";
    let of_team = [
        code("ada", team),
        code("mia", team),
        code("tom", team),
        code("zoe", team),
    ];
    assert_eq!(ids(pairs_of(&of_team[..3], &[])), [(1, 2), (1, 3)]);
    assert_eq!(ids(pairs_of(&of_team, &[])), []);
}

#[test]
fn whoever_was_merged_counts_for_the_one_who_stays() {
    let ines = at("ines@example.com").row(1);
    let merged = PersonRow {
        merged_into: Some(ines.contact_id),
        ..at("i.ferrer@example.com").row(2)
    };
    let another = at("i.ferrer+shop@example.com").row(3);
    let read = || {
        let mut read = Compared::default();
        for row in [&ines, &merged, &another] {
            read.person(row.clone());
        }
        read
    };
    assert_eq!(ids(found(read(), &[])), [(1, 3)]);
    // What somebody said about the one who was merged holds for the one who stayed.
    assert_eq!(ids(found(read(), &[(2, 3)])), []);

    // The one it leads to was removed, or is made up, and so nobody is there.
    let mut read = Compared::default();
    read.person(merged);
    read.person(another);
    assert_eq!(ids(found(read, &[])), []);
}

#[test]
fn two_companies_of_one_name_may_be_one() {
    let company = |id: u128, name: Option<&str>, belongs_to: Option<u128>| CompanyRow {
        id: Uuid::from_u128(id),
        created_at: TEST_NOW,
        form: name.map(compared),
        belongs_to: belongs_to.map(Uuid::from_u128),
    };
    let mut read = Compared::default();
    read.company(company(1, Some("Birch Boats"), None));
    read.company(company(2, Some("BIRCH boats"), None));
    // A part of the first one.
    read.company(company(3, Some("Birch Boats"), Some(1)));
    read.company(company(4, Some("Cedar Tools"), None));
    read.company(company(5, None, None));
    read.company(company(6, None, None));
    let why = Why {
        reasons: BTreeSet::from([Name]),
        sure: false,
    };
    assert_eq!(found(read, &[]), [(1, 2, why)]);
}
