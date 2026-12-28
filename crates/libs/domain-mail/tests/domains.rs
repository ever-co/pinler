// SPDX-License-Identifier: Apache-2.0
//! Records as they stand at real domains, and what is said about each.

use std::collections::BTreeMap;

use ever_pinler_domain_mail::{
    Answer, Finding, Lookups, Match, Policy, State, belong_together, dkim, dkim_place, dmarc,
    dmarc_places, first_dmarc_record, is_selector, joined_spf, spf,
};

const NOTHING: [&str; 0] = [];

fn records(texts: &[&str]) -> Answer {
    Answer::Records(texts.iter().map(|text| (*text).to_owned()).collect())
}

fn spf_of(text: &str) -> Finding {
    spf(&records(&[text]), None)
}

#[test]
fn an_spf_record_is_read_as_receivers_read_it() {
    for fine in [
        "v=spf1 include:_spf.example.com -all",
        "v=spf1 redirect=_spf.example.com",
        "V=SPF1 MX ~ALL",
    ] {
        let found = spf_of(fine);
        assert_eq!(
            (found.state, found.record.as_deref()),
            (State::Found, Some(fine))
        );
        assert_eq!(found.problems, NOTHING, "{fine}");
    }
    for (record, problem) in [
        (
            "v=spf1 +all",
            "The SPF record ends in +all, so any server may send for the domain.",
        ),
        (
            "v=spf1 all",
            "The SPF record ends in +all, so any server may send for the domain.",
        ),
        (
            "v=spf1 mx ?all",
            "The SPF record ends in ?all, so it says nothing about other servers.",
        ),
        (
            "v=spf1 mx",
            "The SPF record has no all at its end, so other servers are not refused.",
        ),
        (
            "v=spf1",
            "The SPF record has no all at its end, so other servers are not refused.",
        ),
        (
            "v=spf1 ptr:example.com -all",
            "The SPF record uses ptr, which receivers are asked not to rely on.",
        ),
    ] {
        let found = spf_of(record);
        assert_eq!(found.state, State::Found, "{record}");
        assert_eq!(found.problems, [problem], "{record}");
    }
    let many = format!("v=spf1 {} ~all", ["include:a.example.com"; 11].join(" "));
    let problem = "The SPF record asks for 11 lookups at its first level; receivers stop at 10.";
    assert_eq!(spf_of(&many).problems, [problem]);
}

#[test]
fn missing_doubled_and_unknown_records_are_told_apart() {
    let none = "No SPF record: receivers cannot tell which servers may send for the domain.";
    for answer in [
        Answer::NoName,
        records(&[]),
        records(&["v=spf10 -all", "other=1"]),
    ] {
        let found = spf(&answer, None);
        assert_eq!((found.state, found.record), (State::Missing, None));
        assert_eq!(found.problems, [none]);
    }
    let twice = spf(&records(&["v=spf1 mx -all", "v=spf1 a -all"]), None);
    assert_eq!((twice.state, twice.record), (State::Other, None));
    let problem = "More than one SPF record: receivers treat that as an error. Join them into one.";
    assert_eq!(twice.problems, [problem]);

    let silent = spf(&Answer::NoAnswer, None);
    assert_eq!(
        (silent.state, silent.problems.len()),
        (State::NotChecked, 1)
    );
    let place = dkim_place("mail", "example.com");
    let silent = dkim(&place, &Answer::NoAnswer, None);
    let problem = "No name server answered for mail._domainkey.example.com, so nothing is known about this record.";
    assert_eq!(
        (silent.state, silent.problems),
        (State::NotChecked, vec![problem.to_owned()])
    );
    let silent = dmarc("example.com", &[Answer::NoAnswer]);
    assert_eq!(silent.finding.state, State::NotChecked);
}

#[test]
fn a_wanted_spf_record_stands_inside_the_one_of_the_domain() {
    let wanted = "v=spf1 include:mail.example.net ip4:192.0.2.0/24 ~all";
    let check = |record| spf(&records(&[record]), Some(wanted));
    for enough in [
        wanted,
        "v=spf1 a IP4:192.0.2.0/24 +include:Mail.Example.net -all",
    ] {
        assert_eq!(check(enough).state, State::Found, "{enough}");
    }
    let own = "v=spf1 include:_spf.example.org -include:mail.example.net -all";
    let found = check(own);
    assert_eq!(
        (found.state, found.record.as_deref()),
        (State::Other, Some(own))
    );
    assert_eq!(
        found.problems,
        [
            "The SPF record does not name include:mail.example.net.",
            "The SPF record does not name ip4:192.0.2.0/24.",
        ]
    );

    for (record, joined) in [
        (
            "v=spf1 mx -all",
            "v=spf1 mx include:mail.example.net ip4:192.0.2.0/24 -all",
        ),
        (
            "v=spf1 mx",
            "v=spf1 mx include:mail.example.net ip4:192.0.2.0/24",
        ),
        (
            "v=spf1 redirect=_spf.example.org",
            "v=spf1 include:mail.example.net ip4:192.0.2.0/24 redirect=_spf.example.org",
        ),
        (
            "v=spf1 ip4:192.0.2.0/24 ~all",
            "v=spf1 ip4:192.0.2.0/24 include:mail.example.net ~all",
        ),
    ] {
        assert_eq!(joined_spf(record, wanted), joined);
        assert_eq!(check(joined).state, State::Found, "{joined}");
        assert_eq!(joined_spf(joined, wanted), joined);
    }
}

/// Follows the records of a small world until nothing more is asked for.
fn followed(record: &str, world: &[(&str, &str)]) -> (Lookups, usize) {
    let world: BTreeMap<_, _> = world.iter().copied().collect();
    let mut lookups = Lookups::of(record);
    let mut asked = 0;
    while let Some(name) = lookups.next() {
        let answer = match world.get(name) {
            Some(&"no answer") => Answer::NoAnswer,
            Some(record) => records(&[record]),
            None => Answer::NoName,
        };
        lookups.give(&answer);
        asked += 1;
    }
    (lookups, asked)
}

#[test]
fn lookups_count_through_the_records_that_are_included() {
    let world = [
        (
            "a.example",
            "v=spf1 include:b.example mx a:x.example ip4:192.0.2.1 -all",
        ),
        ("b.example", "v=spf1 exists:%{i}.b.example ?all"),
        ("round.example", "v=spf1 include:round.example -all"),
        ("silent.example", "no answer"),
    ];
    let (lookups, asked) = followed("v=spf1 include:a.example ptr -all", &world);
    assert_eq!((lookups.count(), asked), (6, 2));
    assert_eq!(lookups.problems(), NOTHING);

    // Behind `all` nobody looks at a redirect.
    let (lookups, asked) = followed("v=spf1 ~all redirect=a.example", &world);
    assert_eq!((lookups.count(), asked), (0, 0));
    let (lookups, asked) = followed("v=spf1 REDIRECT=A.example", &world);
    assert_eq!((lookups.count(), asked), (5, 2));
    let (lookups, asked) = followed("v=spf1 include:%{d}.example -all", &world);
    assert_eq!((lookups.count(), asked), (1, 0));

    let too_many = "The SPF record needs more than 10 lookups with the records it includes; receivers stop there.";
    let (lookups, asked) = followed("v=spf1 include:round.example -all", &world);
    assert_eq!((lookups.count(), asked), (11, 10));
    assert_eq!(lookups.problems(), [too_many]);
    let ten = format!("v=spf1 {} -all", ["mx"; 10].join(" "));
    assert_eq!(followed(&ten, &world).0.problems(), NOTHING);
    let eleven = format!("v=spf1 {} include:a.example -all", ["mx"; 10].join(" "));
    let (lookups, asked) = followed(&eleven, &world);
    assert_eq!((lookups.problems().len(), asked), (1, 0));

    let (lookups, _) = followed(
        "v=spf1 include:gone.example include:silent.example -all",
        &world,
    );
    assert_eq!(
        lookups.problems(),
        [
            "The SPF record includes gone.example, which has no single SPF record: receivers treat that as an error.",
            "No name server answered for silent.example, so the lookups behind it are not counted.",
        ]
    );
    let mut done = Lookups::of("v=spf1 -all");
    done.give(&records(&["v=spf1 mx -all"]));
    assert_eq!(done.count(), 0);
}

#[test]
fn a_key_is_found_missing_withdrawn_or_another_one() {
    let place = dkim_place("s1", "example.com");
    assert_eq!(place, "s1._domainkey.example.com");
    let key = "v=DKIM1; k=rsa; p=MIGfMA0GCSq";
    let check = |texts: &[&str], wanted| dkim(&place, &records(texts), wanted);
    for wanted in [None, Some(key), Some("p=MIGf MA0G CSq; v=DKIM1")] {
        let found = check(&["other", key], wanted);
        assert_eq!(
            (found.state, found.record.as_deref()),
            (State::Found, Some(key))
        );
        assert_eq!(found.problems, NOTHING);
    }
    let other = check(&[key], Some("v=DKIM1; p=MIGfOTHER"));
    assert_eq!(
        (other.state, other.record.as_deref()),
        (State::Other, Some(key))
    );
    let problem = "The DKIM key at s1._domainkey.example.com is another one than the mail service signs with.";
    assert_eq!(other.problems, [problem]);
    let withdrawn = check(&["v=DKIM1; p="], Some(key));
    assert_eq!((withdrawn.state, withdrawn.record), (State::Other, None));
    let problem = "The DKIM key at s1._domainkey.example.com is withdrawn: its p= is empty.";
    assert_eq!(withdrawn.problems, [problem]);
    for answer in [Answer::NoName, records(&["text"])] {
        let missing = dkim(&place, &answer, Some(key));
        assert_eq!((missing.state, missing.record), (State::Missing, None));
        let problem = "No DKIM key at s1._domainkey.example.com: mail signed with this selector cannot be checked.";
        assert_eq!(missing.problems, [problem]);
    }

    assert!(
        ["mail", "s1", "20261223", "a.b_c-d"]
            .into_iter()
            .all(is_selector)
    );
    let long = "a".repeat(64);
    assert!(!["", "a b", "é", "a/b", &long].into_iter().any(is_selector));
}

fn policy(texts: &[&str]) -> Policy {
    dmarc("example.com", &[records(texts)])
}

#[test]
fn a_dmarc_rule_that_refuses_and_reports_is_fine() {
    let strict = "v=DMARC1; p=reject; rua=mailto:reports@example.com; adkim=S";
    let found = policy(&["other", strict]);
    assert_eq!(
        (found.finding.state, found.finding.record.as_deref()),
        (State::Found, Some(strict))
    );
    assert_eq!(found.finding.problems, NOTHING);
    assert_eq!((found.dkim, found.spf), (Match::Strict, Match::Relaxed));
    assert_eq!(found.domain.as_deref(), Some("example.com"));

    let weak = policy(&["v=DMARC1; p=none"]).finding;
    assert_eq!(weak.state, State::Found);
    assert_eq!(
        weak.problems,
        [
            "The DMARC rule is p=none: mail that fails the checks is still delivered.",
            "The DMARC record asks for no reports (rua=), so nobody learns of failing mail.",
        ]
    );
    let without = policy(&["v=DMARC1; rua=mailto:a@example.com"]).finding;
    assert_eq!(without.state, State::Other);
    assert_eq!(
        without.problems,
        ["The DMARC record has no p= rule, so receivers ignore it."]
    );
    let twice = policy(&[strict, "v=DMARC1; p=none"]).finding;
    assert_eq!((twice.state, twice.record), (State::Other, None));
    assert_eq!(
        twice.problems,
        ["More than one DMARC record: receivers ignore them all."]
    );
    let missing = policy(&[]);
    assert_eq!(
        (missing.finding.state, missing.domain),
        (State::Missing, None)
    );
    let problem = "No DMARC record: receivers get no rule for mail that fails the checks.";
    assert_eq!(missing.finding.problems, [problem]);

    let first = first_dmarc_record("reports@example.com");
    assert_eq!(first, "v=DMARC1; p=none; rua=mailto:reports@example.com");
    assert_eq!(policy(&[&first]).finding.state, State::Found);
}

#[test]
fn a_domain_above_speaks_for_one_without_a_rule() {
    let news = "news.mail.example.com";
    let places = dmarc_places(news);
    assert_eq!(
        places,
        [
            "_dmarc.news.mail.example.com",
            "_dmarc.mail.example.com",
            "_dmarc.example.com"
        ]
    );
    let above = "v=DMARC1; p=reject; sp=none; rua=mailto:a@example.com";
    let answers = [Answer::NoName, records(&[]), records(&[above])];
    let found = dmarc(news, &answers);
    assert_eq!(
        (found.finding.state, found.domain.as_deref()),
        (State::Found, Some("example.com"))
    );
    let problem = "The DMARC rule is sp=none: mail that fails the checks is still delivered.";
    assert_eq!(found.finding.problems, [problem]);
    let own = "v=DMARC1; p=quarantine; sp=none; rua=mailto:a@example.com";
    let found = dmarc(news, &[records(&[own])]);
    assert_eq!(
        (found.finding.problems.len(), found.domain.as_deref()),
        (0, Some(news))
    );
    // Without an answer in between nobody knows which rule holds.
    let found = dmarc(news, &[Answer::NoName, Answer::NoAnswer, records(&[above])]);
    assert_eq!(found.finding.state, State::NotChecked);
    // The registry speaks for domains that have nothing to do with each other.
    let registry = dmarc(
        "a.co.example",
        &[records(&[]), records(&["v=DMARC1; p=none; psd=y"])],
    );
    assert_eq!(
        (registry.finding.state, registry.domain),
        (State::Found, None)
    );

    let long = "l.k.j.i.h.g.f.e.d.c.b.example.com";
    let places = dmarc_places(long);
    assert_eq!(
        (places.len(), places[1].as_str()),
        (7, "_dmarc.f.e.d.c.b.example.com")
    );
    assert_eq!(places[6], "_dmarc.example.com");
    assert_eq!(dmarc_places("example"), ["_dmarc.example"]);
}

#[test]
fn the_key_belongs_to_the_address_or_not() {
    let relaxed = |checked, sender| belong_together(checked, sender, Match::Relaxed, None);
    assert!(relaxed("Example.com.", "example.com"));
    assert!(relaxed("example.com", "news.example.com"));
    assert!(relaxed("bounce.example.com", "example.com"));
    for (checked, sender) in [
        ("mailservice.example", "example.com"),
        ("badexample.com", "example.com"),
        ("com", "example.com"),
        ("", "example.com"),
        ("example.com", ""),
    ] {
        assert!(!relaxed(checked, sender), "{checked} {sender}");
    }

    let (left, right) = ("bounce.example.com", "news.example.com");
    assert!(!relaxed(left, right));
    assert!(belong_together(
        left,
        right,
        Match::Relaxed,
        Some("example.com")
    ));
    assert!(!belong_together(left, right, Match::Relaxed, Some("com")));
    assert!(!belong_together(
        "bounce.example.net",
        right,
        Match::Relaxed,
        Some("example.com")
    ));
    assert!(!belong_together(
        left,
        "example.com",
        Match::Strict,
        Some("example.com")
    ));
    assert!(belong_together(
        "example.com",
        "EXAMPLE.com",
        Match::Strict,
        None
    ));
}

#[test]
fn what_no_record_can_be_is_not_read() {
    let long = format!("v=spf1 {} -all", "mx ".repeat(4000));
    assert_eq!(spf_of(&long).state, State::Missing);
    let many: Vec<_> = (0..200)
        .map(|number| format!("text {number}"))
        .chain(["v=spf1 -all".to_owned()])
        .collect();
    assert_eq!(spf(&Answer::Records(many), None).state, State::Missing);
    for text in [
        "v=spf1 = : / :: =a include: redirect= +++all",
        "v=spf1é",
        "é",
        "\u{0}",
        "p==;=;;p",
    ] {
        spf(&records(&[text]), Some(text));
        dkim("a", &records(&[text]), Some(text));
        dmarc("", &[records(&[text])]);
        dmarc(text, &[records(&[&format!("v=DMARC1;{text}")])]);
        joined_spf(text, text);
        Lookups::of(text).give(&records(&[text]));
    }
}
