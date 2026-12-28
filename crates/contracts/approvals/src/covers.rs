// SPDX-License-Identifier: Apache-2.0
//! What a yes stands for.

use ever_pinler_core::id::PersonMark;
use ever_pinler_core::problem::{FieldProblem, Problem};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use time::OffsetDateTime;
use uuid::Uuid;

use crate::fingerprint::Fingerprint;
use crate::person::ById;
use crate::purpose::PurposeKind;
use crate::refusals::{check_covers, each_letter_asks, texts_unread};

/// How many texts one yes covers at most.
pub const MAX_TEXTS: usize = 50;

/// Who gets it.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum People {
    /// One person.
    One {
        /// The mark of who it is, because an approval outlives an erase.
        person: PersonMark,
    },
    /// The people of a snapshot, who never change.
    Snapshot {
        /// The snapshot.
        snapshot: Uuid,
        /// How many they are.
        count: u32,
    },
    /// Whoever comes in from now on.
    WhoEnters {
        /// The mark of the rule that lets them in.
        rule: Fingerprint,
        /// How many a day at most.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        most_a_day: Option<u32>,
    },
    /// One person, the way a yes named them before it kept a mark. It is read, with the fingerprint it was given, and
    /// nothing can make one.
    #[serde(untagged)]
    OneById {
        /// Who it is.
        one: ById,
    },
}

/// How fast it goes out.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
pub struct Pace {
    /// When it starts. Left out: with the yes.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        with = "time::serde::rfc3339::option"
    )]
    #[schemars(with = "Option<String>", extend("format" = "date-time"))]
    pub starts_at: Option<OffsetDateTime>,
    /// How many a day at most.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub most_a_day: Option<u32>,
    /// How many an hour at most.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub most_an_hour: Option<u32>,
}

/// Whether the later texts go without another question.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum GoOn {
    /// Each waits for a yes of its own.
    #[default]
    AskEach,
    /// This yes is for all of them.
    All,
}

/// Sentences written for single people, all of them before the yes.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
pub struct PersonalTexts {
    /// The mark of all of them together.
    pub mark: Fingerprint,
    /// How many there are.
    pub count: u32,
    /// How many of them a person read.
    pub read: u32,
}

impl PersonalTexts {
    /// Whether a yes may cover them. This is the one place that says how many have to be read: today all of them.
    #[must_use]
    pub const fn may_be_approved(&self) -> bool {
        self.read == self.count
    }
}

/// Everything a yes stands for. Its fingerprint changes with each member. One that is not used is left out of the
/// written form, so a member that is added later changes no fingerprint from before.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
pub struct Covers {
    /// The mark of each text before names are filled in, in the order they go out: 1 to [`MAX_TEXTS`]. With a
    /// [`plan`](Self::plan) there may be none, for something that spends and sends nothing.
    pub texts: Vec<Fingerprint>,
    /// Who gets it. Left out for nobody: a text alone, which is approved before it is known who gets it, a page, or a plan
    /// without a mail. Such a yes sends nothing by itself.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub people: Option<People>,
    /// The mark of the sender. Left out where nobody is written to, and for service mail, which any sender may send.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sender: Option<Fingerprint>,
    /// How fast it goes out.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pace: Option<Pace>,
    /// Whether the later texts go without another question.
    #[serde(default)]
    pub go_on: GoOn,
    /// The sentences written for single people.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub personal: Option<PersonalTexts>,
    /// The mark of what follows from it: the steps of an automation, how a comparison is decided, or the days a page opens
    /// and closes. For a plan of several records it is the mark over the ordered marks of their rows, so each part can check
    /// that its row is in the yes without knowing the others.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub plan: Option<Fingerprint>,
}

impl Covers {
    /// These texts and nothing else yet.
    #[must_use]
    pub const fn texts(texts: Vec<Fingerprint>) -> Self {
        Self {
            texts,
            people: None,
            sender: None,
            pace: None,
            go_on: GoOn::AskEach,
            personal: None,
            plan: None,
        }
    }

    /// Whether one yes may cover all of this for this purpose, or the refusal with its sentence. Whoever makes an approval
    /// asks this before a person presses the button, and `delivery` asks again before it queues.
    pub fn fits(&self, purpose: PurposeKind) -> Result<(), Problem> {
        let wrong = self.wrong_members(purpose);
        if !wrong.is_empty() {
            return Err(check_covers(wrong));
        }
        let is_for_one = matches!(
            self.people,
            Some(People::One { .. } | People::OneById { .. })
        );
        let is_one_letter = self.texts.len() == 1 && is_for_one && self.go_on == GoOn::AskEach;
        if purpose.is_a_letter() && !is_one_letter {
            return Err(each_letter_asks());
        }
        match &self.personal {
            Some(personal) if !personal.may_be_approved() => {
                Err(texts_unread(personal.count, personal.read))
            }
            _ => Ok(()),
        }
    }

    fn wrong_members(&self, purpose: PurposeKind) -> Vec<FieldProblem> {
        let mut wrong = Vec::new();
        let mut add = |path: &str, message: String| {
            let path = path.to_owned();
            wrong.push(FieldProblem { path, message });
        };
        if self.texts.is_empty() && self.plan.is_none() {
            add("texts", "must name at least one text".to_owned());
        }
        if self.texts.len() > MAX_TEXTS {
            add("texts", format!("must be at most {MAX_TEXTS} texts"));
        }
        let writes_to_people = self.people.is_some() && !self.texts.is_empty();
        let is_service = purpose == PurposeKind::Service;
        if writes_to_people && self.sender.is_none() && !is_service {
            add("sender", "must say who sends it".to_owned());
        }
        let personal = self.personal.as_ref();
        if personal.is_some_and(|personal| personal.read > personal.count) {
            add(
                "personal.read",
                "must be at most how many there are".to_owned(),
            );
        }
        let pace = self.pace.as_ref();
        let limits = pace.map(|pace| [pace.most_a_day, pace.most_an_hour]);
        if limits.is_some_and(|limits| limits.contains(&Some(0))) {
            add("pace", "must let at least one go out".to_owned());
        }
        wrong
    }
}

#[cfg(test)]
mod tests {
    use ever_pinler_core::id::ContactId;
    use serde_json::json;
    use time::macros::datetime;

    use super::*;

    fn mark(digit: char) -> Fingerprint {
        Fingerprint::parse(digit.to_string().repeat(64)).expect("a fingerprint")
    }

    fn letter() -> Covers {
        Covers {
            people: Some(People::One {
                person: PersonMark::of(ContactId(Uuid::from_u128(1))),
            }),
            sender: Some(mark('b')),
            ..Covers::texts(vec![mark('a')])
        }
    }

    #[test]
    fn a_letter_is_one_text_for_one_person() {
        assert_eq!(letter().fits(PurposeKind::Outreach), Ok(()));
        let snapshot = Uuid::from_u128(2);
        let refused = [
            Covers {
                texts: vec![mark('a'), mark('c')],
                ..letter()
            },
            Covers {
                people: Some(People::Snapshot { snapshot, count: 2 }),
                ..letter()
            },
            Covers {
                people: Some(People::WhoEnters {
                    rule: mark('d'),
                    most_a_day: Some(1),
                }),
                ..letter()
            },
            Covers {
                people: None,
                ..letter()
            },
            Covers {
                go_on: GoOn::All,
                ..letter()
            },
        ];
        for covers in refused {
            for purpose in [PurposeKind::Outreach, PurposeKind::Reply] {
                assert_eq!(covers.fits(purpose), Err(each_letter_asks()), "{covers:?}");
            }
            for purpose in [PurposeKind::Marketing, PurposeKind::Service] {
                assert_eq!(covers.fits(purpose), Ok(()), "{covers:?}");
            }
        }
    }

    #[test]
    fn a_letter_from_before_the_marks_is_read_and_written_as_it_was() {
        let mut written = serde_json::to_value(letter()).expect("JSON");
        written["people"] = json!({ "one": { "contact": Uuid::from_u128(1) } });
        let before: Covers = serde_json::from_value(written.clone()).expect("covers");
        assert_ne!(before, letter());
        assert_eq!(before.fits(PurposeKind::Outreach), Ok(()));
        assert_eq!(serde_json::to_value(before).ok(), Some(written.clone()));
        written["people"] = json!({ "one": { "name": "Ines" } });
        assert!(serde_json::from_value::<Covers>(written).is_err());
    }

    #[test]
    fn a_yes_to_write_to_people_says_who_sends_it() {
        let from_anybody = Covers {
            sender: None,
            ..letter()
        };
        for purpose in [
            PurposeKind::Marketing,
            PurposeKind::Outreach,
            PurposeKind::Reply,
        ] {
            let refused = from_anybody.fits(purpose).expect_err("refused");
            assert_eq!(&*refused.code, "validation_failed", "{purpose:?}");
            assert_eq!(refused.errors[0].path, "sender", "{purpose:?}");
        }
        assert_eq!(from_anybody.fits(PurposeKind::Service), Ok(()));
        let spends = Covers {
            plan: Some(mark('e')),
            texts: Vec::new(),
            ..from_anybody
        };
        assert_eq!(
            spends.fits(PurposeKind::Marketing),
            Ok(()),
            "without a text"
        );
    }

    #[test]
    fn a_yes_may_be_for_nobody_and_from_nobody() {
        let campaign = Covers {
            plan: Some(mark('e')),
            ..Covers::texts(Vec::new())
        };
        let page = Covers {
            plan: Some(mark('e')),
            ..Covers::texts(vec![mark('a')])
        };
        for covers in [campaign, page] {
            assert_eq!(covers.fits(PurposeKind::Marketing), Ok(()), "{covers:?}");
            let letter = covers.fits(PurposeKind::Outreach);
            assert_eq!(letter, Err(each_letter_asks()), "{covers:?}");
        }
    }

    fn wrong(covers: &Covers) -> Vec<String> {
        let problem = covers.fits(PurposeKind::Marketing).expect_err("refused");
        assert_eq!(&*problem.code, "validation_failed");
        problem.errors.into_iter().map(|one| one.path).collect()
    }

    #[test]
    fn a_yes_covers_1_to_50_texts_or_a_plan() {
        let many = |count| Covers::texts(vec![mark('a'); count]);
        assert_eq!(many(MAX_TEXTS).fits(PurposeKind::Marketing), Ok(()));
        assert_eq!(wrong(&many(MAX_TEXTS + 1)), ["texts"]);
        assert_eq!(wrong(&many(0)), ["texts"]);
        let spends = Covers {
            plan: Some(mark('e')),
            ..many(0)
        };
        assert_eq!(spends.fits(PurposeKind::Marketing), Ok(()));
        let stands_still = Covers {
            pace: Some(Pace {
                most_an_hour: Some(0),
                ..Pace::default()
            }),
            ..many(1)
        };
        assert_eq!(wrong(&stands_still), ["pace"]);
    }

    #[test]
    fn every_personal_text_is_read_before_the_yes() {
        let with = |count, read| Covers {
            personal: Some(PersonalTexts {
                mark: mark('f'),
                count,
                read,
            }),
            ..Covers::texts(vec![mark('a')])
        };
        assert_eq!(with(183, 183).fits(PurposeKind::Marketing), Ok(()));
        let sample = with(183, 10).fits(PurposeKind::Marketing);
        assert_eq!(sample, Err(texts_unread(183, 10)));
        assert_eq!(wrong(&with(3, 4)), ["personal.read"]);
    }

    #[test]
    fn what_is_not_used_is_not_written() {
        let alone = serde_json::to_value(Covers::texts(vec![mark('a')])).expect("JSON");
        let digits = "a".repeat(64);
        assert_eq!(alone, json!({ "texts": [digits], "go_on": "ask-each" }));
        let full = Covers {
            pace: Some(Pace {
                starts_at: Some(datetime!(2026-03-02 09:00 UTC)),
                most_a_day: Some(200),
                most_an_hour: None,
            }),
            go_on: GoOn::All,
            people: Some(People::Snapshot {
                snapshot: Uuid::nil(),
                count: 214,
            }),
            plan: Some(mark('e')),
            ..letter()
        };
        let written = serde_json::to_value(&full).expect("JSON");
        let expected = json!({
            "texts": ["a".repeat(64)],
            "people": { "snapshot": { "snapshot": Uuid::nil(), "count": 214 } },
            "sender": "b".repeat(64),
            "pace": { "starts_at": "2026-03-02T09:00:00Z", "most_a_day": 200 },
            "go_on": "all",
            "plan": "e".repeat(64),
        });
        assert_eq!(written, expected);
        let back: Covers = serde_json::from_value(written).expect("covers");
        assert_eq!(back, full);
    }
}
