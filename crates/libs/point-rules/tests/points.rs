// SPDX-License-Identifier: Apache-2.0
//! Rules, points and lines, against sums that were worked out by hand.

#![allow(clippy::expect_used, reason = "a test stops at a case it cannot read")]

use std::collections::BTreeMap;

use ever_pinler_point_rules::{
    About, DAYS_THAT_COUNT, Fact, FactValue, HalfIn, Happening, Known, MOST_RULES, Never, People,
    Rule, Rules, Score, Test, When, Words, Wrong, count,
};
use time::macros::date;
use time::{Date, Duration};

const INTEREST: &str = r"
score: interest
about: people
rules:
  - { did: forms.filled-in, where: { form: [ask-for-a-demo] }, points: 40, at_most: 40, half_in: 30 days }
  - { did: inbox.answered, where: { sorted: [interested] }, points: 35, at_most: 35, half_in: 30 days }
  - { did: inbox.answered, not_where: { sorted: [interested, by-a-machine] }, points: 15, at_most: 15, half_in: 30 days }
  - { did: delivery.followed-link, once_for: message, points: 6, at_most: 24, half_in: 30 days }
  - { did: subscribers.left, points: -30, half_in: 90 days }
";
const COMPANIES: &str = r#"
score: worth-a-look
about: companies
rules:
  - { did: signals.job-ads, where: { ours: ["yes"] }, points: 15, at_most: 30, half_in: 30 days }
  - { fact: employees, from: 10, to: 200, points: 20 }
  - { fact: country, one_of: [PT, ES], points: 15 }
  - { fact: uses, one_of: [], points: 15 }
  - { active_people: 30 days, points: 10, at_most: 30 }
"#;

fn read(yaml: &str) -> Rules {
    Rules::read(yaml).expect("rules")
}

fn did(did: &str, with: &[(&str, &str)], on: Date, times: u32) -> Happening {
    let with = with
        .iter()
        .map(|(name, value)| ((*name).to_owned(), (*value).to_owned()));
    Happening {
        did: did.to_owned(),
        with: with.collect(),
        on,
        times,
    }
}

fn fact(name: &str, value: FactValue, on: Option<Date>) -> Fact {
    Fact {
        fact: name.to_owned(),
        value,
        on,
        has_source: true,
    }
}

fn text(word: &str) -> FactValue {
    FactValue::Text(word.to_owned())
}

/// The person of the example in the spec.
fn ana() -> Known {
    let form = [("form", "ask-for-a-demo")];
    Known {
        did: vec![
            did("forms.filled-in", &form, date!(2027 - 03 - 01), 1),
            did(
                "inbox.answered",
                &[("sorted", "interested")],
                date!(2027 - 02 - 27),
                1,
            ),
            did(
                "delivery.followed-link",
                &[("link", "prices"), ("message", "a")],
                date!(2027 - 02 - 24),
                1,
            ),
            did(
                "delivery.followed-link",
                &[("link", "prices"), ("message", "b")],
                date!(2027 - 02 - 24),
                1,
            ),
            did(
                "subscribers.left",
                &[("audience", "tips")],
                date!(2027 - 03 - 02),
                1,
            ),
        ],
        ..Known::default()
    }
}

fn points(score: &Score) -> Vec<(usize, i32, u32)> {
    let lines = score.lines.iter();
    lines
        .map(|line| (line.rule, line.points, line.times))
        .collect()
}

#[test]
fn the_lines_of_the_example_add_up_to_its_number() {
    let rules = read(INTEREST);
    let score = count(&rules, &ana(), date!(2027 - 03 - 03)).expect("a score");
    // 40 after 2 of 30 days is 38.2, 35 after 4 is 31.9, 6 after 7 is 5.1, -30 after 1 of 90 is -29.8.
    assert_eq!(
        points(&score),
        [(0, 38, 1), (1, 31, 1), (3, 10, 2), (4, -29, 1)]
    );
    assert_eq!((score.sum(), score.value(), score.gone), (50, 50, 0));

    // 30 days later: 19.1, 15.95, 2.55 twice, -23.6.
    let later = count(&rules, &ana(), date!(2027 - 04 - 02)).expect("a score");
    assert_eq!(
        points(&later),
        [(0, 19, 1), (1, 15, 1), (3, 4, 2), (4, -23, 1)]
    );
    assert_eq!(later.value(), 15);

    // Before the first of it there is no score, and that is not 0.
    assert_eq!(count(&rules, &ana(), date!(2027 - 02 - 23)), None);
    assert_eq!(
        count(&rules, &Known::default(), date!(2027 - 03 - 03)),
        None
    );
}

#[test]
fn points_fade_by_whole_days_and_end_after_a_year() {
    let half: Vec<(HalfIn, [i32; 5])> = vec![
        // after 0, 1, 7, 14 and 365 days
        (HalfIn::Days7, [40, 36, 20, 10, 0]),
        (HalfIn::Days14, [40, 38, 28, 20, 0]),
        (HalfIn::Days30, [40, 39, 34, 28, 0]),
        (HalfIn::Days60, [40, 39, 36, 34, 0]),
        (HalfIn::Days90, [40, 39, 37, 35, 2]),
        (HalfIn::Months6, [40, 39, 38, 37, 9]),
        (HalfIn::Months12, [40, 39, 39, 38, 20]),
    ];
    let on = date!(2026 - 01 - 01);
    for (half_in, right) in half {
        for sign in [1, -1] {
            let rules = Rules {
                score: "one".to_owned(),
                about: About::People,
                rules: vec![Rule {
                    when: When::Did {
                        did: "forms.filled-in".to_owned(),
                        with: BTreeMap::new(),
                        without: BTreeMap::new(),
                        once_for: None,
                        half_in,
                    },
                    points: 40 * sign,
                    at_most: None,
                }],
            };
            let known = Known {
                did: vec![did("forms.filled-in", &[], on, 1)],
                ..Known::default()
            };
            for (days, right) in [0, 1, 7, 14, DAYS_THAT_COUNT].into_iter().zip(right) {
                let score = count(&rules, &known, on + Duration::days(days)).expect("a score");
                assert_eq!(score.sum(), right * sign, "{half_in:?} after {days} days");
                assert_eq!(score.gone, u32::from(right == 0));
                assert_eq!(score.value(), (right * sign).max(0));
            }
            let after = on + Duration::days(DAYS_THAT_COUNT + 1);
            assert_eq!(count(&rules, &known, after), None);
        }
    }
}

#[test]
fn a_rule_gives_at_most_its_points_and_counts_a_message_once() {
    let rules = read(INTEREST);
    let day = date!(2027 - 03 - 03);
    let follow = |message: &str, link: &str, days: i64, times: u32| {
        let with = [("message", message), ("link", link)];
        did(
            "delivery.followed-link",
            &with,
            day - Duration::days(days),
            times,
        )
    };
    // 6 for a, b, c and d, then 24 are reached. The older e and f count nothing. Again a and four times b add nothing.
    let known = Known {
        did: vec![
            follow("f", "prices", 9, 1),
            follow("a", "prices", 0, 1),
            follow("a", "prices", 5, 1),
            follow("b", "ovens", 0, 4),
            follow("c", "prices", 0, 1),
            follow("d", "prices", 0, 1),
            follow("e", "prices", 2, 1),
        ],
        ..Known::default()
    };
    let score = count(&rules, &known, day).expect("a score");
    assert_eq!(points(&score), [(3, 18, 3), (3, 6, 1)]);
    assert_eq!((score.sum(), score.gone), (24, 2));

    // 15 of an answer, and one of a machine that no rule finds.
    let answers = [("later", 0), ("by-a-machine", 0), ("later", 1)];
    let known = Known {
        did: answers
            .map(|(sorted, days)| {
                did(
                    "inbox.answered",
                    &[("sorted", sorted)],
                    day - Duration::days(days),
                    1,
                )
            })
            .to_vec(),
        ..Known::default()
    };
    let score = count(&rules, &known, day).expect("a score");
    assert_eq!((points(&score), score.gone), (vec![(2, 15, 1)], 1));
}

#[test]
fn a_company_counts_by_signals_facts_and_people() {
    let rules = read(COMPANIES);
    let day = date!(2027 - 03 - 03);
    let known = Known {
        did: vec![
            did(
                "signals.job-ads",
                &[("ours", "yes")],
                day - Duration::days(30),
                1,
            ),
            did("signals.job-ads", &[("ours", "no")], day, 9),
        ],
        facts: vec![
            fact(
                "employees",
                FactValue::Number(45.0),
                Some(day - Duration::days(366)),
            ),
            fact("country", text("PT"), Some(day - Duration::days(400))),
            fact("country", text("ES"), Some(day - Duration::days(365))),
            fact("uses", text("ovens"), Some(day)),
        ],
        active: vec![
            day,
            day - Duration::days(30),
            day - Duration::days(31),
            day + Duration::days(1),
        ],
    };
    let score = count(&rules, &known, day).expect("a score");
    // 20 for two people, 15 for the younger fact about the country, 10 for an old fact, 7 for an ad of 30 days.
    assert_eq!(
        points(&score),
        [(4, 20, 2), (2, 15, 1), (1, 10, 1), (0, 7, 1)]
    );
    assert_eq!(score.lines[1].on, Some(day - Duration::days(365)));

    let facts = |facts: Vec<Fact>| Known {
        facts,
        ..Known::default()
    };
    let nothing = [
        facts(vec![fact("employees", FactValue::Number(45.0), None)]),
        facts(vec![fact("employees", FactValue::Number(9.0), Some(day))]),
        facts(vec![fact("employees", FactValue::Number(200.5), Some(day))]),
        facts(vec![fact(
            "employees",
            FactValue::Number(f64::NAN),
            Some(day),
        )]),
        facts(vec![fact("employees", text("45"), Some(day))]),
        facts(vec![fact("country", text("DE"), Some(day))]),
        facts(vec![fact(
            "country",
            text("PT"),
            Some(day + Duration::days(1)),
        )]),
        facts(vec![Fact {
            has_source: false,
            ..fact("country", text("PT"), Some(day))
        }]),
    ];
    for known in nothing {
        assert_eq!(count(&rules, &known, day), None, "{known:?}");
    }
}

#[test]
fn of_several_times_only_those_count_that_give_points() {
    let rules = read(INTEREST);
    let day = date!(2027 - 03 - 03);
    let one = |name: &str, with: &[(&str, &str)], times: u32| {
        let known = Known {
            did: vec![did(name, with, day, times)],
            ..Known::default()
        };
        let score = count(&rules, &known, day).expect("a score");
        (points(&score), score.gone)
    };
    let form = [("form", "ask-for-a-demo")];
    assert_eq!(one("forms.filled-in", &form, 2), (vec![(0, 40, 1)], 1));
    assert_eq!(one("delivery.followed-link", &[], 3), (vec![(3, 18, 3)], 0));
    assert_eq!(one("delivery.followed-link", &[], 9), (vec![(3, 24, 4)], 5));
    let (lines, gone) = one("subscribers.left", &[], u32::MAX);
    assert_eq!((lines, gone), (vec![(4, -i32::MAX, u32::MAX)], 0));
}

/// The file of a score with one rule.
fn file_of(about: &str, rule: &str) -> String {
    format!("score: x\nabout: {about}\nrules:\n  - {{ {rule} }}\n")
}

/// Each file is refused with its sentence, and a mistake in a rule says which one.
fn are_refused(files: &[(String, &str)]) {
    for (file, sentence) in files {
        let refused = Rules::read(file).expect_err(file);
        assert_eq!(refused.to_string(), *sentence, "{file}");
        let is_of_the_file = matches!(refused.what, Wrong::HowMany | Wrong::Name);
        assert_eq!(refused.rule, (!is_of_the_file).then_some(0), "{file}");
    }
}

#[test]
fn what_is_wrong_in_a_score_about_people_is_said_in_a_sentence() {
    let people = |rule: &str| file_of("people", rule);
    let did = "did: forms.filled-in";
    are_refused(&[
        (
            people(&format!("{did}, points: 101, half_in: 7 days")),
            "Points go from \u{2212}100 to 100.",
        ),
        (
            people(&format!("{did}, points: -101, half_in: 7 days")),
            "Points go from \u{2212}100 to 100.",
        ),
        (
            people(&format!("{did}, points: 99999999999, half_in: 7 days")),
            "Points go from \u{2212}100 to 100.",
        ),
        (
            people(&format!("{did}, points: 0, half_in: 7 days")),
            "A rule without points says nothing.",
        ),
        (
            people(&format!("{did}, half_in: 7 days")),
            "A rule without points says nothing.",
        ),
        (
            people(&format!("{did}, points: 5")),
            "Choose how fast it fades. What somebody did three years ago says little about today.",
        ),
        (
            people(&format!("{did}, points: 5, at_most: 0, half_in: 7 days")),
            "The most points of a rule are more than 0.",
        ),
        (
            people("points: 5"),
            "A rule asks for one thing: something that happened, a fact, or people who were active.",
        ),
        (
            people(&format!("{did}, fact: country, points: 5")),
            "A rule asks for one thing: something that happened, a fact, or people who were active.",
        ),
        (
            people("did: signals.job-ads, points: 5, half_in: 7 days"),
            "A score about people counts only what they did with us.",
        ),
        (
            people("fact: country, one_of: [PT], points: 5"),
            "A score about people counts only what they did with us.",
        ),
        (
            people("active_people: 30 days, points: 5"),
            "A score about people counts only what they did with us.",
        ),
    ]);
}

#[test]
fn what_is_wrong_in_a_score_about_companies_is_said_in_a_sentence() {
    let companies = |rule: &str| file_of("companies", rule);
    are_refused(&[
        (
            companies("did: forms.filled-in, points: 5, half_in: 7 days"),
            "A score about companies counts signals, facts and how many of their people were active.",
        ),
        (
            companies("fact: employees, points: 5"),
            "Say what the fact has to be: from, to, or one of some words.",
        ),
        (
            companies("fact: employees, from: 9, to: 8, points: 5"),
            "Say what the fact has to be: from, to, or one of some words.",
        ),
        (
            companies("fact: employees, from: .nan, points: 5"),
            "Say what the fact has to be: from, to, or one of some words.",
        ),
        (
            companies("fact: employees, from: 9, one_of: [x], points: 5"),
            "Say what the fact has to be: from, to, or one of some words.",
        ),
        (
            companies("fact: employees, from: 9, half_in: 7 days, points: 5"),
            "'half_in' does not belong to this kind of rule.",
        ),
        (
            companies("did: signals.news, from: 9, half_in: 7 days, points: 5"),
            "'from' does not belong to this kind of rule.",
        ),
        (
            companies("active_people: 366 days, points: 5"),
            "The time is a number of days, 1 to 365, such as \"30 days\".",
        ),
        (
            companies("active_people: a month, points: 5"),
            "The time is a number of days, 1 to 365, such as \"30 days\".",
        ),
    ]);
}

#[test]
fn what_is_wrong_in_the_file_of_a_score_is_said() {
    let many = "  - { did: a.b, points: 1, half_in: 7 days }\n".repeat(MOST_RULES + 1);
    are_refused(&[
        (
            "score: X y\nabout: people\nrules:\n  - { did: a.b, points: 1, half_in: 7 days }"
                .to_owned(),
            "The name of a score has small letters and hyphens, at most 60.",
        ),
        (
            "score: x\nabout: people\nrules: []".to_owned(),
            "A score has 1 to 30 rules.",
        ),
        (
            format!("score: x\nabout: people\nrules:\n{many}"),
            "A score has 1 to 30 rules.",
        ),
    ]);
    let people = |rule: &str| file_of("people", rule);
    let did = "did: forms.filled-in";
    for unread in [
        "",
        "score: x",
        &people(&format!("{did}, points: 5, half_in: 8 days")),
        &people(&format!("{did}, points: 5, half_in: 7 days, fades: never")),
        &people(&format!("{did}, points: many, half_in: 7 days")),
        &file_of("everybody", &format!("{did}, points: 5, half_in: 7 days")),
    ] {
        let refused = Rules::read(unread).expect_err(unread);
        assert!(matches!(refused.what, Wrong::Unread(_)), "{unread}");
    }
}

#[test]
fn what_can_never_stand_in_a_rule_is_refused() {
    let never = Never::read("names: [birthday, first-name, age]").expect("a list");
    for name in [
        "birthday",
        "person.birthday",
        "person.first-name",
        "person.firstName",
        "First_Name",
        "crm.age-2",
    ] {
        assert!(never.refuses(name).is_some(), "{name}");
    }
    for name in [
        "forms.filled-in",
        "form-name",
        "first",
        "language",
        "message",
        "birthdays",
    ] {
        assert_eq!(never.refuses(name), None, "{name}");
    }
    let rule = |rest: &str| {
        let file = format!(
            "score: x\nabout: people\nrules:\n  - {{ did: a.b, points: 1, half_in: 7 days }}\n  - {{ {rest}, points: 1, half_in: 7 days }}"
        );
        never.check(&read(&file))
    };
    assert_eq!(rule("did: forms.filled-in"), Ok(()));
    for rest in [
        "did: crm.birthday",
        "did: a.b, where: { age: [x] }",
        "did: a.b, not_where: { age: [x] }",
        "did: a.b, once_for: age",
    ] {
        let refused = rule(rest).expect_err(rest);
        assert_eq!(refused.rule, Some(1));
        assert!(
            refused
                .to_string()
                .ends_with("' can never stand in a rule.")
        );
    }
    assert!(Never::read("names: ['-']").is_err());
    assert!(Never::read("words: [x]").is_err());
}

#[test]
fn a_file_that_is_written_reads_the_same() {
    for file in [INTEREST, COMPANIES] {
        let rules = read(file);
        let written = rules.to_yaml();
        assert_eq!(Rules::read(&written).as_ref(), Ok(&rules), "{written}");
        assert_eq!(read(&written).to_yaml(), written);
    }
    let first = "score: interest\nabout: people\nrules:\n  - did: forms.filled-in\n    where: { form: [ask-for-a-demo] }\n    points: 40\n    at_most: 40\n    half_in: 30 days\n";
    assert!(read(INTEREST).to_yaml().starts_with(first));

    let hard = [
        "",
        " ",
        "yes",
        "null",
        "~",
        "4.0",
        "a: b",
        "- x",
        "#",
        "\"\\",
        "é\n\t\u{0}",
        "\u{2028}",
        "[x]",
        "{x}",
        "on",
        "2027-03-03",
        "'",
    ];
    for word in hard {
        let settings = BTreeMap::from([(word.to_owned(), vec![word.to_owned(), "x".to_owned()])]);
        let rules = Rules {
            score: "hard".to_owned(),
            about: About::Companies,
            rules: vec![
                Rule {
                    when: When::Did {
                        did: format!("signals.{word}"),
                        with: settings.clone(),
                        without: settings,
                        once_for: Some(word.to_owned()),
                        half_in: HalfIn::Months6,
                    },
                    points: -7,
                    at_most: None,
                },
                Rule {
                    when: When::Fact {
                        fact: word.to_owned(),
                        test: Test::Between(Some(-0.5), None),
                    },
                    points: 7,
                    at_most: Some(1),
                },
            ],
        };
        let written = rules.to_yaml();
        assert_eq!(Rules::read(&written), Ok(rules), "{written}");
    }
}

#[test]
fn the_lines_of_ten_thousand_scores_add_up() {
    let mut seed = 3_u64;
    let mut next = |below: usize| {
        seed = seed
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        usize::try_from(seed >> 33).expect("a number") % below
    };
    let ids = [
        "forms.filled-in",
        "inbox.answered",
        "delivery.followed-link",
        "subscribers.left",
    ];
    let sorted = ["interested", "later", "by-a-machine"];
    let day = date!(2027 - 03 - 03);
    let rules = read(INTEREST);
    for _ in 0..10_000 {
        let happenings = (0..next(60)).map(|_| {
            let message = next(9).to_string();
            let with = [
                ("form", "ask-for-a-demo"),
                ("sorted", sorted[next(3)]),
                ("message", &message),
            ];
            let on = day - Duration::days(i64::try_from(next(380)).expect("days") - 5);
            did(
                ids[next(4)],
                &with,
                on,
                u32::try_from(next(4)).expect("times"),
            )
        });
        let known = Known {
            did: happenings.collect(),
            ..Known::default()
        };
        let Some(score) = count(&rules, &known, day) else {
            continue;
        };
        let sum: i32 = score.lines.iter().map(|line| line.points).sum();
        assert_eq!(score.sum(), sum);
        assert_eq!(score.value(), sum.clamp(0, 100));
        for (place, rule) in rules.rules.iter().enumerate() {
            let points = score.lines.iter().filter(|line| line.rule == place);
            let points: i32 = points.map(|line| line.points).sum();
            assert!(rule.at_most.is_none_or(|most| points.abs() <= most));
        }
        assert!(score.lines.iter().all(|line| line.points != 0));
        assert!(
            score
                .lines
                .is_sorted_by(|one, other| one.points >= other.points)
        );

        let mut turned = known.clone();
        turned.did.reverse();
        assert_eq!(count(&rules, &turned, day).as_ref(), Some(&score));

        let short = score.clone().with_at_most(6);
        assert!(short.lines.len() <= 6);
        assert_eq!((short.sum(), short.gone), (score.sum(), score.gone));
    }
}

#[test]
fn a_line_says_what_happened() {
    let entry = |name: &str, sentences: &[&str]| {
        let sentences = sentences.iter().map(|sentence| (*sentence).to_owned());
        (name.to_owned(), sentences.collect::<Vec<_>>())
    };
    let months =
        "January February March April May June July August September October November December";
    let words = Words {
        did: BTreeMap::from([
            entry(
                "forms.filled-in",
                &[
                    "Filled in *{form}* at {place}",
                    "Filled in *{form}*",
                    "Filled in a form",
                ],
            ),
            entry(
                "delivery.followed-link",
                &["Followed *{link}*", "Followed a link"],
            ),
            entry("subscribers.left", &["Left *{list}*"]),
        ]),
        facts: BTreeMap::from([entry("employees", &["{employees} people work there"])]),
        active_people: People {
            one: "One of ours there was active".to_owned(),
            many: "{times} of ours there were active".to_owned(),
        },
        twice: "{what}, twice".to_owned(),
        times: "{what}, {times} times".to_owned(),
        dated: "{what}, {day} {month}".to_owned(),
        months: months.split(' ').map(str::to_owned).collect(),
    };
    let name = |setting: &str, value: &str| match (setting, value) {
        (_, "ask-for-a-demo") => "Ask for a {demo}".to_owned(),
        (_, "prices") => "Prices".to_owned(),
        _ => value.to_owned(),
    };
    let day = date!(2027 - 03 - 03);
    let rules = read(INTEREST);
    let score = count(&rules, &ana(), day).expect("a score");
    let sentences: Vec<Option<String>> = score
        .lines
        .iter()
        .map(|line| words.sentence(line, &rules.rules[line.rule], name))
        .collect();
    let right = [
        Some("Filled in *Ask for a {demo}*, 1 March"),
        None,
        Some("Followed *Prices*, twice, 24 February"),
        None,
    ];
    assert_eq!(sentences, right.map(|sentence| sentence.map(str::to_owned)));

    let rules = read(COMPANIES);
    let known = Known {
        facts: vec![fact("employees", FactValue::Number(45.0), Some(day))],
        active: vec![day, day, day],
        ..Known::default()
    };
    let score = count(&rules, &known, day).expect("a score");
    let says = |line: usize| {
        let line = &score.lines[line];
        words.sentence(line, &rules.rules[line.rule], name)
    };
    assert_eq!(says(0).as_deref(), Some("3 of ours there were active"));
    assert_eq!(says(1).as_deref(), Some("45 people work there, 3 March"));

    let follow = did("delivery.followed-link", &[], day, 3);
    let known = Known {
        did: vec![follow],
        ..Known::default()
    };
    let rules = read(INTEREST);
    let score = count(&rules, &known, day).expect("a score");
    let sentence = words.sentence(&score.lines[0], &rules.rules[3], name);
    assert_eq!(
        sentence.as_deref(),
        Some("Followed a link, 3 times, 3 March")
    );
}
