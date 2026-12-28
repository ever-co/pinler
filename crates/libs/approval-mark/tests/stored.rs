// SPDX-License-Identifier: Apache-2.0
//! Marks that were stored never change, and each change of what a yes covers gives another one.
#![expect(
    clippy::expect_used,
    reason = "a test stops at the first thing that is not as it set it up"
)]

use ever_pinler_approval_mark::{approve, fingerprint, mark, plan_holds, plan_mark};
use ever_pinler_approvals_api::{
    Approval, Approver, Covers, Fingerprint, GoOn, Pace, People, PersonMark, PersonalTexts,
    PurposeKind, approval_outdated, changed_since_read, each_letter_asks, texts_unread,
};
use ever_pinler_core::id::ContactId;
use serde::Deserialize;
use serde_json::json;
use time::macros::datetime;
use uuid::Uuid;

/// A yes somebody gave once, with the fingerprint that stands on it. The fingerprints were not made by this library:
/// `python -c` with `json.dumps(sort_keys=True, separators=(",", ":"))` and `hashlib.sha256` gives them.
#[derive(Deserialize)]
struct Stored {
    what: String,
    covers: Covers,
    fingerprint: Fingerprint,
}

fn stored() -> Vec<Stored> {
    serde_json::from_str(include_str!("../fixtures/covers.json")).expect("the stored cases")
}

fn letter(digit: char) -> Fingerprint {
    Fingerprint::parse(digit.to_string().repeat(64)).expect("a mark")
}

fn covers() -> Covers {
    let snapshot = People::Snapshot {
        snapshot: Uuid::from_u128(1),
        count: 214,
    };
    Covers {
        people: Some(snapshot),
        sender: Some(letter('b')),
        pace: Some(Pace {
            most_a_day: Some(100),
            ..Pace::default()
        }),
        ..Covers::texts(vec![letter('a')])
    }
}

fn made(covers: &Covers) -> Fingerprint {
    fingerprint(covers).expect("a fingerprint")
}

fn yes(covers: &Covers) -> Approval {
    let read = made(covers);
    let now = datetime!(2026-03-02 09:00 UTC);
    let by = Approver::LocalOwner;
    let yes = approve(covers.clone(), PurposeKind::Marketing, &read, by, now);
    yes.expect("a yes")
}

#[test]
fn a_fingerprint_from_before_is_the_same_today() {
    let stored = stored();
    assert_eq!(stored.len(), 22);
    for (index, one) in stored.iter().enumerate() {
        assert_eq!(made(&one.covers), one.fingerprint, "{}", one.what);
        let others = &stored[index + 1..];
        let is_alone = others
            .iter()
            .all(|other| other.fingerprint != one.fingerprint);
        assert!(is_alone, "{} differs from every other", one.what);
    }
}

#[test]
fn each_change_needs_a_new_yes() {
    let approved = yes(&covers());
    let one_more = People::Snapshot {
        snapshot: Uuid::from_u128(1),
        count: 215,
    };
    let changes = [
        (
            "a text",
            Covers {
                texts: vec![letter('c')],
                ..covers()
            },
        ),
        (
            "a person",
            Covers {
                people: Some(one_more),
                ..covers()
            },
        ),
        (
            "the sender",
            Covers {
                sender: Some(letter('c')),
                ..covers()
            },
        ),
        (
            "the pace",
            Covers {
                pace: None,
                ..covers()
            },
        ),
        (
            "go on",
            Covers {
                go_on: GoOn::All,
                ..covers()
            },
        ),
        (
            "the plan",
            Covers {
                plan: Some(letter('c')),
                ..covers()
            },
        ),
    ];
    assert_eq!(approved.counts_for(&made(&covers())), Ok(()));
    for (what, changed) in changes {
        let counts = approved.counts_for(&made(&changed));
        assert_eq!(counts, Err(approval_outdated()), "{what}");
    }
}

#[test]
fn a_yes_is_to_what_was_read_and_to_what_one_yes_may_cover() {
    let now = datetime!(2026-03-02 09:00 UTC);
    let ask = |covers: &Covers, purpose, read: &Fingerprint| {
        approve(covers.clone(), purpose, read, Approver::LocalOwner, now).map(|_| ())
    };
    let marketing = PurposeKind::Marketing;
    assert_eq!(ask(&covers(), marketing, &made(&covers())), Ok(()));
    let older = ask(&covers(), marketing, &letter('d'));
    assert_eq!(older, Err(changed_since_read()));

    let as_a_letter = ask(&covers(), PurposeKind::Outreach, &made(&covers()));
    assert_eq!(as_a_letter, Err(each_letter_asks()));
    let ines = People::One {
        person: PersonMark::of(ContactId(Uuid::from_u128(2))),
    };
    let one_letter = Covers {
        people: Some(ines),
        ..covers()
    };
    let read = made(&one_letter);
    assert_eq!(ask(&one_letter, PurposeKind::Outreach, &read), Ok(()));

    let personal = PersonalTexts {
        mark: letter('e'),
        count: 40,
        read: 39,
    };
    let unread = Covers {
        personal: Some(personal),
        ..covers()
    };
    let refused = ask(&unread, marketing, &made(&unread));
    assert_eq!(refused, Err(texts_unread(40, 39)));
}

#[test]
fn a_part_finds_its_own_row_in_the_plan() {
    let rows = [
        json!({"kind": "e-mail", "record": 1, "day": "2026-03-02"}),
        json!({"kind": "letter", "record": 2, "day": "2026-03-05"}),
    ];
    let marks: Vec<Fingerprint> = rows.iter().map(|row| mark(row).expect("a mark")).collect();
    let plan = plan_mark(&marks).expect("a mark");
    let without_a_mail = Covers {
        plan: Some(plan),
        ..Covers::texts(Vec::new())
    };
    let approved = yes(&without_a_mail);
    assert!(plan_holds(&approved, &marks, &rows[1]));

    let mut later = rows[1].clone();
    later["day"] = json!("2026-03-06");
    assert!(!plan_holds(&approved, &marks, &later), "another day");
    let with_mine = [marks[0].clone(), mark(&later).expect("a mark")];
    assert!(!plan_holds(&approved, &with_mine, &later), "another plan");
    let turned = [marks[1].clone(), marks[0].clone()];
    assert!(!plan_holds(&approved, &turned, &rows[1]), "another order");
    assert!(!plan_holds(&yes(&covers()), &marks, &rows[1]), "no plan");
    let other = Approval::issue(
        without_a_mail,
        letter('f'),
        Approver::LocalOwner,
        approved.at(),
    );
    assert!(!plan_holds(&other, &marks, &rows[1]), "not what was signed");
}

#[test]
fn the_order_of_members_does_not_matter_and_every_character_does() {
    let one = mark(&json!({"subject": "News", "text": "Zoë"})).expect("a mark");
    let turned = mark(&json!({"text": "Zoë", "subject": "News"})).expect("a mark");
    assert_eq!(one, turned);
    let other = mark(&json!({"subject": "News", "text": "Zoe"})).expect("a mark");
    assert_ne!(one, other);
}
