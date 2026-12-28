// SPDX-License-Identifier: Apache-2.0
//! The fields a module answers for itself: what it is asked for a rule, what is made of its answers, and that the suite for
//! such a module notices each fault planted into the fake.

use std::sync::atomic::{AtomicU64, Ordering};

use async_trait::async_trait;
use ever_pinler_audience_rule::testing::own_fields_conformance::{self, Bench};
use ever_pinler_audience_rule::testing::{FakeOwnFields, File, own_field};
use ever_pinler_audience_rule::{Backend as _, Fields, Held, KnownValue, OnePerson, check};
use ever_pinler_core::contract::{Answer, Failure};
use ever_pinler_core::id::ContactId;
use ever_pinler_core::name::DeclName;
use ever_pinler_core::principal::Workspace;
use ever_pinler_people_api::{
    AskOwnFields, FactValue, FieldChoice, FieldKind, InText, OwnAnswers, OwnFields, OwnPeople,
    OwnQuestion, OwnTest, PersonField, Rule,
};
use ever_pinler_projects_api::ProjectId;
use ever_pinler_test_utils::{CountedIds, TEST_NOW, two_workspaces};
use serde_json::{Value, json};
use time::Duration;
use uuid::Uuid;

use super::{Written, rule};

const LETTER: Uuid = CountedIds::nth(7);

fn field(name: &str, kind: FieldKind, has_about: bool) -> PersonField {
    PersonField {
        name: name.parse().expect("a name"),
        label: name.replace('.', " "),
        phrase: None,
        kind,
        has_about,
        in_text: InText::Never,
    }
}

fn choices() -> FieldKind {
    let choice = |value: &str| FieldChoice {
        value: value.to_owned(),
        label: value.to_owned(),
    };
    FieldKind::Choice(["yes", "later", "no"].map(choice).to_vec())
}

/// One field of each kind, some of them about a letter.
fn letters() -> OwnFields {
    let fields = [
        ("letters.got", FieldKind::Day, true),
        ("letters.answered", choices(), true),
        ("letters.opened", FieldKind::Number, true),
        ("letters.place", FieldKind::Text, false),
        ("letters.wanted", FieldKind::YesOrNo, false),
        ("letters.topic", FieldKind::Id, false),
    ];
    let fields = fields.map(|(name, kind, has_about)| own_field(field(name, kind, has_about)));
    OwnFields {
        name: DeclName::from_static("letters.fields"),
        fields: fields.to_vec(),
    }
}

/// Fields of two modules, and one of `people`.
fn fields(is_on: bool) -> Fields {
    let shop = OwnFields {
        name: DeclName::from_static("shop.fields"),
        fields: vec![own_field(field("shop.revenue", FieldKind::Cents, false))],
    };
    let country = field("people.country", FieldKind::Text, false);
    Fields::new([country])
        .and_own(&letters(), is_on)
        .and_own(&shop, true)
}

fn one(field: &str, test: Value) -> Value {
    let mut rule = json!({ "where": { "field": field } });
    rule["where"]["test"] = test;
    rule
}

/// A rule with every test that is put together, and one of them twice.
fn wide() -> Rule {
    let about = json!({
        "where": { "field": "letters.got", "about": LETTER, "test": { "not-in-last-days": 7 } }
    });
    rule(json!({ "all": [
        about,
        { "any": [
            one("letters.answered", json!({ "none-of": ["no"] })),
            one("letters.answered", json!("not-known")),
        ] },
        { "not": one("shop.revenue", json!({ "more-than": 900 })) },
        one("people.country", json!({ "is": "Norway" })),
    ] }))
}

fn nobody(asked: &[OwnQuestion]) -> OwnAnswers {
    OwnAnswers {
        held: vec![Vec::new(); asked.len()],
        next: None,
    }
}

#[test]
fn each_module_is_asked_once_for_the_single_tests() {
    let fields = fields(true);
    let wide = wide();
    let checked = check(&wide, &fields).expect("a right rule");
    let asked = checked.own_questions();
    let asked: Vec<(String, Vec<String>)> = asked
        .iter()
        .map(|request| {
            let questions = request.asked.iter().map(|question| {
                let about = if question.about.is_some() {
                    "/letter"
                } else {
                    ""
                };
                format!(
                    "{}{about} {}",
                    question.field,
                    super::word_of(&question.test)
                )
            });
            (request.by.to_string(), questions.collect())
        })
        .collect();
    let letters = [
        "letters.got/letter known",
        "letters.got/letter in-last-days",
        "letters.answered known",
        "letters.answered any-of",
    ];
    let expected = [
        (
            "letters.fields".to_owned(),
            letters.map(str::to_owned).to_vec(),
        ),
        (
            "shop.fields".to_owned(),
            vec!["shop.revenue more-than".to_owned()],
        ),
    ];
    assert_eq!(asked, expected);
    assert_eq!(checked.check_countable(), Ok(()));
}

#[test]
fn a_condition_is_put_together_from_the_answers() {
    let fields = fields(true);
    let wide = wide();
    let checked = check(&wide, &fields).expect("a right rule");
    let mut held = Held::default();
    let mut count = 0;
    for request in checked.own_questions() {
        let people = request.asked.iter().map(|_| {
            count += 1;
            (0..count)
                .map(|id| ContactId(CountedIds::nth(id)))
                .collect()
        });
        let answers = OwnAnswers {
            held: people.collect(),
            next: None,
        };
        held.take(&request.asked, answers)
            .expect("an answer to each");
    }
    let answered = checked.answered(&held).expect("every answer");
    let expected = "((one of 1 and not one of 2) and ((one of 3 and not one of 4) or not one of 3) \
                    and not one of 5 and people.country is)";
    assert_eq!(answered.ask(&Written), expected);
}

#[test]
fn a_rule_is_not_asked_before_every_answer_is_there() {
    let fields = fields(true);
    let wide = wide();
    let checked = || check(&wide, &fields).expect("a right rule");
    let [letters, shop] = <[_; 2]>::try_from(checked().own_questions()).expect("two modules");
    let mut held = Held::default();
    let is_missing = |held: &Held| {
        let mistake = checked().answered(held).expect_err("an answer is missing");
        assert_eq!(mistake.kind, Failure::Retry);
        assert_eq!(mistake.code, "field_not_answered");
        mistake.person.expect("a sentence")
    };
    let sentence = "The field letters got could not be asked just now. Try again in a minute.";
    assert_eq!(is_missing(&held), sentence);
    held.take(&shop.asked, nobody(&shop.asked))
        .expect("an answer");
    let first = ContactId(CountedIds::nth(1));
    let page = |next| OwnAnswers {
        next,
        ..nobody(&letters.asked)
    };
    held.take(&letters.asked, page(Some(first)))
        .expect("a page");
    assert_eq!(is_missing(&held), sentence, "there is another page");
    held.take(&letters.asked, page(None))
        .expect("the last page");
    checked().answered(&held).expect("every answer");

    let few = nobody(&letters.asked[1..]);
    let mistake = held.take(&letters.asked, few).expect_err("one is missing");
    assert_eq!(
        (mistake.kind, &*mistake.code),
        (Failure::Permanent, "wrong_answer")
    );
}

#[test]
fn a_person_is_found_by_each_of_their_ids_and_on_each_page() {
    let fields = fields(true);
    let known = rule(one("letters.got", json!("known")));
    let ids = [3, 9, 20].map(|id| ContactId(CountedIds::nth(id)));
    let checked = check(&known, &fields).expect("a right rule");
    let [request] = <[_; 1]>::try_from(checked.own_questions()).expect("one module");
    let mut held = Held::default();
    let pages = [
        (vec![ids[1], ids[0]], Some(ids[1])),
        (vec![ids[2]], None),
        // Somebody who asks about many people names some of them at a time.
        (vec![ids[1]], None),
    ];
    for (people, next) in pages {
        let answers = OwnAnswers {
            held: vec![people],
            next,
        };
        held.take(&request.asked, answers).expect("a page");
    }
    let answered = checked.answered(&held).expect("every answer");
    let other = ContactId(CountedIds::nth(4));
    for (whose, fits) in [
        (vec![ids[0]], true),
        (vec![other, ids[1]], true),
        (vec![ids[2], other], true),
        (vec![other], false),
    ] {
        let person = OnePerson {
            ids: &whose,
            known: &[],
            now: TEST_NOW,
        };
        assert_eq!(answered.ask(&person), fits, "{whose:?}");
        assert_eq!(person.held(&ids), fits, "{whose:?}");
        let explained = answered.explain(&person, |_, _| None);
        assert_eq!(
            (explained.fits, explained.conditions[0].holds),
            (fits, fits)
        );
    }
}

#[test]
fn a_rule_asks_only_what_the_module_answers() {
    let mut few = letters();
    few.fields[0].tests = vec![OwnTest::InLastDays];
    few.fields[1].counts = false;
    let fields = Fields::default().and_own(&few, true);
    let sentence = "cannot be compared this way";
    for test in [json!("known"), json!({ "not-in-last-days": 7 })] {
        let (code, errors) = super::refused(one("letters.got", test), &fields);
        assert_eq!(code, "validation_failed");
        assert_eq!(
            errors,
            [("rule.where.test".to_owned(), sentence.to_owned())]
        );
    }
    let recent = rule(one("letters.got", json!({ "in-last-days": 7 })));
    let checked = check(&recent, &fields).expect("a right rule");
    assert_eq!(checked.check_countable(), Ok(()));
    let single = rule(one("letters.answered", json!("known")));
    let checked = check(&single, &fields).expect("a right rule");
    let refused = checked
        .check_countable()
        .expect_err("nobody can count them");
    assert_eq!(
        (refused.status, &*refused.code),
        (409, "field_not_countable")
    );
    let sentence = "This rule asks about letters answered, which can be looked up for one person but \
                    not for everybody.";
    assert_eq!(refused.message, sentence);
}

#[test]
fn a_field_of_a_module_that_is_off_is_refused_by_its_name() {
    let (code, _) = super::refused(one("letters.got", json!("known")), &fields(false));
    assert_eq!(code, "field_not_available");
    let file = File::read();
    let (people, modules) = file.kept_by_modules();
    assert!(
        people
            .named(&DeclName::from_static("people.country"))
            .is_some()
    );
    let names: Vec<&str> = modules.iter().map(|module| module.name.as_str()).collect();
    assert_eq!(
        names,
        [
            "delivery.fields",
            "scoring.fields",
            "shop.fields",
            "subscribers.fields"
        ]
    );
}

/// What a careless module could get wrong.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Fault {
    None,
    /// Counts the last days from its own clock.
    AsksItsClock,
    /// Takes the day where somebody asks from, and not the one in UTC.
    TakesTheirDay,
    CountsDaysToCome,
    ForgetsWhatItIsAbout,
    /// Answers in the order of its fields.
    MixesTheOrder,
    MixesProjects,
    MixesWorkspaces,
    /// Answers about everybody, whoever is named.
    AnswersEverybody,
    /// Says after the first page that there is no other one.
    EndsEarly,
    /// Reads a page for each question and goes on where the last of them ends, so that others lose people.
    CutsAtTheLongest,
    /// Begins each page anew.
    BeginsAnew,
    /// Names somebody once for each row.
    NamesTwice,
    ErasesNobody,
    ErasesEverywhere,
    AnswersAnything,
}

struct Letters {
    inner: FakeOwnFields,
    fault: Fault,
    first: ProjectId,
    made: AtomicU64,
}

impl Letters {
    fn with(fault: Fault) -> Self {
        Self {
            inner: FakeOwnFields::new(letters()),
            fault,
            first: ProjectId(CountedIds::nth(1)),
            made: AtomicU64::new(1),
        }
    }

    fn next(&self) -> Uuid {
        CountedIds::nth(self.made.fetch_add(1, Ordering::SeqCst))
    }

    /// The question as this fault understands it.
    fn spoil(&self, asked: &mut AskOwnFields) {
        match self.fault {
            Fault::AsksItsClock => asked.now = TEST_NOW,
            Fault::TakesTheirDay => {
                asked.now = asked.now.replace_offset(time::UtcOffset::UTC);
            }
            Fault::ForgetsWhatItIsAbout => {
                for question in &mut asked.asked {
                    question.about = None;
                }
            }
            Fault::MixesProjects => asked.project = self.first,
            Fault::AnswersEverybody => {
                if let OwnPeople::These(ids) = &mut asked.whom
                    && !ids.is_empty()
                {
                    asked.whom = OwnPeople::Everybody {
                        after: None,
                        limit: 20_000,
                    };
                }
            }
            Fault::BeginsAnew => {
                if let OwnPeople::Everybody { after, .. } = &mut asked.whom {
                    *after = None;
                }
            }
            _ => {}
        }
    }

    /// A page for each question, and the end of the last one for all of them.
    fn pages_of_their_own(&self, asked: &AskOwnFields) -> OwnAnswers {
        let [acme, _] = two_workspaces();
        let mut all = OwnAnswers::default();
        for question in &asked.asked {
            let alone = AskOwnFields {
                asked: vec![question.clone()],
                ..asked.clone()
            };
            let page = self.inner.answer(acme.id, &alone).expect("an answer");
            all.held.extend(page.held);
            all.next = all.next.max(page.next);
        }
        all
    }

    fn spoil_answer(&self, asked: &AskOwnFields, answers: &mut OwnAnswers) {
        match self.fault {
            Fault::MixesTheOrder => answers.held.sort_by_key(Vec::len),
            Fault::EndsEarly => answers.next = None,
            Fault::CutsAtTheLongest => *answers = self.pages_of_their_own(asked),
            Fault::NamesTwice => {
                for people in &mut answers.held {
                    people.extend_from_within(..);
                }
            }
            Fault::CountsDaysToCome => {
                let later = AskOwnFields {
                    now: asked.now + Duration::days(1),
                    ..asked.clone()
                };
                let [acme, _] = two_workspaces();
                let later = self.inner.answer(acme.id, &later).expect("an answer");
                for (people, later) in answers.held.iter_mut().zip(later.held) {
                    people.extend(later);
                    people.sort_unstable();
                    people.dedup();
                }
            }
            _ => {}
        }
    }
}

#[async_trait]
impl Bench for Letters {
    fn says(&self) -> OwnFields {
        self.inner.says().clone()
    }

    async fn ask(&self, workspace: &Workspace, mut asked: AskOwnFields) -> Answer<OwnAnswers> {
        self.spoil(&mut asked);
        let [acme, _] = two_workspaces();
        let workspace = if self.fault == Fault::MixesWorkspaces {
            acme.id
        } else {
            workspace.id
        };
        let mut answers = match self.inner.answer(workspace, &asked) {
            Err(_) if self.fault == Fault::AnswersAnything => OwnAnswers::default(),
            answers => answers?,
        };
        self.spoil_answer(&asked, &mut answers);
        Ok(answers)
    }

    async fn add_project(&self, _: &Workspace) -> ProjectId {
        ProjectId(self.next())
    }

    async fn add_person(&self, _: &Workspace, _: &[ProjectId]) -> ContactId {
        ContactId(self.next())
    }

    async fn add_about(&self, _: &Workspace, _: ProjectId, _: &PersonField) -> Uuid {
        self.next()
    }

    async fn note(
        &self,
        workspace: &Workspace,
        project: ProjectId,
        contact: ContactId,
        value: KnownValue,
    ) -> Vec<KnownValue> {
        self.inner
            .add(workspace.id, project, contact, value.clone());
        // Whoever answered a letter got it that day.
        let answered = DeclName::from_static("letters.answered");
        if value.field != answered {
            return vec![value];
        }
        let got = KnownValue {
            field: DeclName::from_static("letters.got"),
            about: value.about,
            value: FactValue::Day(TEST_NOW.date()),
        };
        self.inner.add(workspace.id, project, contact, got.clone());
        vec![value, got]
    }

    async fn erase(&self, workspace: &Workspace, contact: ContactId, project: Option<ProjectId>) {
        let from = match self.fault {
            Fault::ErasesNobody => return,
            Fault::ErasesEverywhere => None,
            _ => project,
        };
        self.inner.erase(workspace.id, contact, from);
    }
}

/// Runs every case with this fault, and answers the names of those that failed.
async fn failed(fault: Fault) -> Vec<&'static str> {
    macro_rules! run {
        ($($case:ident),+ $(,)?) => {{
            let mut failed = Vec::new();
            $(
                let bench = Letters::with(fault);
                let case = tokio::spawn(async move { own_fields_conformance::$case(&bench).await });
                if case.await.is_err() {
                    failed.push(stringify!($case));
                }
            )+
            failed
        }};
    }
    run!(answering, naming, paging, keeping_apart, erasing, refusing)
}

#[tokio::test]
async fn the_fake_passes_the_suite() {
    assert_eq!(failed(Fault::None).await, [] as [&str; 0]);
}

#[tokio::test]
async fn the_suite_notices_every_planted_fault() {
    for (fault, case) in [
        (Fault::AsksItsClock, "answering"),
        (Fault::TakesTheirDay, "answering"),
        (Fault::CountsDaysToCome, "answering"),
        (Fault::ForgetsWhatItIsAbout, "answering"),
        (Fault::MixesTheOrder, "answering"),
        (Fault::NamesTwice, "answering"),
        (Fault::AnswersEverybody, "naming"),
        (Fault::EndsEarly, "paging"),
        (Fault::CutsAtTheLongest, "paging"),
        (Fault::BeginsAnew, "paging"),
        (Fault::MixesProjects, "keeping_apart"),
        (Fault::MixesWorkspaces, "keeping_apart"),
        (Fault::ErasesNobody, "erasing"),
        (Fault::ErasesEverywhere, "erasing"),
        (Fault::AnswersAnything, "refusing"),
    ] {
        let failed = failed(fault).await;
        assert!(
            failed.contains(&case),
            "{fault:?} fails {failed:?}, not {case}"
        );
    }
}
