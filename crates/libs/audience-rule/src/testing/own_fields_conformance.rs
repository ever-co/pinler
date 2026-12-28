// SPDX-License-Identifier: Apache-2.0
//! What every module holds to that answers for fields of its own, `people.own-fields@1`:
//!
//! ```ignore
//! #[tokio::test]
//! async fn the_fields_of_letters_are_answered() {
//!     own_fields_conformance::answering(&LettersBench::new().await).await;
//! }
//! ```
//!
//! The suite makes up people with values of each declared field, notes them with the bench, and compares every answer with
//! the one of [`FakeOwnFields`]. Each function wants a bench of its own, without any person.

use std::collections::BTreeSet;

use async_trait::async_trait;
use ever_pinler_core::contract::Answer;
use ever_pinler_core::id::ContactId;
use ever_pinler_core::principal::Workspace;
use ever_pinler_people_api::{
    AskOwnFields, FactValue, FieldKind, MAX_OWN_IDS, MAX_OWN_PAGE, MAX_OWN_QUESTIONS, OwnAnswers,
    OwnField, OwnFields, OwnPeople, OwnQuestion, OwnTest, PersonField, RuleTest,
};
use ever_pinler_projects_api::ProjectId;
use ever_pinler_test_utils::{CountedIds, TEST_NOW, two_workspaces};
use time::{Duration, OffsetDateTime};
use uuid::Uuid;

use super::FakeOwnFields;
use crate::memory::KnownValue;

/// What a suite needs of the module it tests.
#[async_trait]
pub trait Bench: Send + Sync {
    /// What the module declares.
    fn says(&self) -> OwnFields;

    /// Asks the module, in this workspace.
    async fn ask(&self, workspace: &Workspace, asked: AskOwnFields) -> Answer<OwnAnswers>;

    /// Makes a project in this workspace, and the workspace when it is not there.
    async fn add_project(&self, workspace: &Workspace) -> ProjectId;

    /// Notes somebody all of these projects know. Each call is somebody new.
    async fn add_person(&self, workspace: &Workspace, projects: &[ProjectId]) -> ContactId;

    /// Makes something this field is about in a project, such as an e-mail that was sent.
    async fn add_about(
        &self,
        workspace: &Workspace,
        project: ProjectId,
        field: &PersonField,
    ) -> Uuid;

    /// Makes something the value of this field can name, for a field whose values are ids. `number` is another one each
    /// time. A field that takes every id keeps this.
    async fn add_value(&self, _: &Workspace, _: ProjectId, _: &PersonField, number: u64) -> Uuid {
        CountedIds::nth(0x0A1_0000 + number)
    }

    /// Writes this value of somebody, and answers everything the module knows about them since then because of it: whoever
    /// clicked on an e-mail got it as well. Nothing when the module cannot know this value, such as a day to come.
    async fn note(
        &self,
        workspace: &Workspace,
        project: ProjectId,
        contact: ContactId,
        value: KnownValue,
    ) -> Vec<KnownValue>;

    /// Erases somebody by this id, in one project or in the whole workspace, with the plan of the module.
    async fn erase(&self, workspace: &Workspace, contact: ContactId, project: Option<ProjectId>);
}

/// A project with people of every kind, and the same people in the fake.
struct Desk<'a, B> {
    bench: &'a B,
    says: OwnFields,
    right: FakeOwnFields,
    workspace: Workspace,
    project: ProjectId,
    /// A second project of the same workspace, which knows everybody too.
    other: ProjectId,
    people: Vec<ContactId>,
    asked: Vec<OwnQuestion>,
}

impl<'a, B: Bench> Desk<'a, B> {
    async fn new(bench: &'a B) -> Self {
        let [workspace, _] = two_workspaces();
        let says = bench.says();
        let mut desk = Self {
            bench,
            right: FakeOwnFields::new(says.clone()),
            project: bench.add_project(&workspace).await,
            other: bench.add_project(&workspace).await,
            workspace,
            people: Vec::new(),
            asked: Vec::new(),
            says,
        };
        for own in desk.says.fields.clone() {
            desk.fill(&own).await;
        }
        // Somebody the module knows nothing about.
        desk.somebody(&[]).await;
        desk
    }

    /// Makes up people for one field: each value once, two of them once with another value about something else, and one
    /// value in the other project only.
    async fn fill(&mut self, own: &OwnField) {
        let field = &own.field;
        let (workspace, project) = (self.workspace.clone(), self.project);
        let mut abouts = Vec::new();
        for _ in 0..2 {
            if field.has_about {
                let about = self.bench.add_about(&workspace, project, field).await;
                abouts.push(Some(about));
            } else {
                abouts.push(None);
            }
        }
        let mut ids = Vec::new();
        for number in 0..2 {
            if field.kind == FieldKind::Id {
                let bench = self.bench;
                ids.push(bench.add_value(&workspace, project, field, number).await);
            }
        }
        let values = values_of(&field.kind, &ids);
        let known = |value: &FactValue, about: Option<Uuid>| KnownValue {
            field: field.name.clone(),
            about,
            value: value.clone(),
        };
        for (number, value) in values.iter().enumerate() {
            self.somebody(&[known(value, abouts[number % 2])]).await;
        }
        if field.has_about {
            let (first, last) = (&values[0], &values[values.len() - 1]);
            for [one, two] in [[first, last], [last, first]] {
                let both = [known(one, abouts[0]), known(two, abouts[1])];
                self.somebody(&both).await;
            }
        }
        let elsewhere = self.somebody(&[]).await;
        if !field.has_about && field.kind != FieldKind::Id {
            let there = known(&values[0], None);
            self.note(self.other, elsewhere, &[there]).await;
        }
        let about = if field.has_about { abouts[0] } else { None };
        let abouts: BTreeSet<Option<Uuid>> = [None, about].into();
        for test in tests_of(own, &ids) {
            let each = abouts.iter().map(|about| OwnQuestion {
                field: field.name.clone(),
                about: *about,
                test: test.clone(),
            });
            self.asked.extend(each);
        }
    }

    /// Somebody both projects know, of whom this one knows these values.
    async fn somebody(&mut self, known: &[KnownValue]) -> ContactId {
        let projects = [self.project, self.other];
        let contact = self.bench.add_person(&self.workspace, &projects).await;
        self.note(self.project, contact, known).await;
        self.people.push(contact);
        contact
    }

    async fn note(&self, project: ProjectId, contact: ContactId, known: &[KnownValue]) {
        for value in known {
            let written = self
                .bench
                .note(&self.workspace, project, contact, value.clone())
                .await;
            assert!(written.is_empty() || written.contains(value), "{value:?}");
            for value in written {
                self.right.add(self.workspace.id, project, contact, value);
            }
        }
    }

    fn question(&self, asked: Vec<OwnQuestion>, whom: OwnPeople) -> AskOwnFields {
        AskOwnFields {
            project: self.project,
            now: TEST_NOW,
            asked,
            whom,
        }
    }

    /// Asks everything the suite knows, in parts that are small enough.
    fn questions(&self) -> impl Iterator<Item = &[OwnQuestion]> {
        self.asked.chunks(MAX_OWN_QUESTIONS)
    }

    async fn ask(&self, asked: AskOwnFields) -> OwnAnswers {
        let answers = self.bench.ask(&self.workspace, asked.clone()).await;
        let answers = answers.expect("an answer");
        assert_eq!(answers.held.len(), asked.asked.len(), "one for each");
        for people in &answers.held {
            let once: BTreeSet<&ContactId> = people.iter().collect();
            assert_eq!(once.len(), people.len(), "each once");
        }
        answers
    }

    /// The module names the same people as the fake for these questions.
    async fn answers_like_the_fake(&self, asked: AskOwnFields) -> OwnAnswers {
        let right = self.right.answer(self.workspace.id, &asked);
        let right = right.expect("an answer").held;
        let answers = self.ask(asked.clone()).await;
        for ((question, held), right) in asked.asked.iter().zip(&answers.held).zip(right) {
            assert_eq!(
                sorted(held),
                sorted(&right),
                "{question:?} at {}",
                asked.now
            );
        }
        answers
    }

    /// Everybody the questions hold for, read in pages of this size.
    async fn read(&self, questions: &[OwnQuestion], limit: u32) -> Vec<BTreeSet<ContactId>> {
        let mut read = vec![BTreeSet::new(); questions.len()];
        let mut after = None;
        let mut pages = 0;
        loop {
            pages += 1;
            assert!(pages <= self.people.len() + 1, "the pages never end");
            let whom = OwnPeople::Everybody { after, limit };
            let page = self.ask(self.question(questions.to_vec(), whom)).await;
            let most = usize::try_from(limit).expect("a small number");
            for (people, read) in page.held.iter().zip(&mut read) {
                assert!(people.len() <= most, "a page of {limit}");
                for id in people {
                    let is_behind = after.is_none_or(|after| *id > after);
                    let is_before = page.next.is_none_or(|next| *id <= next);
                    assert!(is_behind && is_before, "{id} is on another page");
                    read.insert(*id);
                }
            }
            if page.next.is_none() {
                return read;
            }
            assert!(page.next > after, "every page goes on");
            after = page.next;
        }
    }

    /// The questions that can be asked about everybody.
    fn counted(&self) -> Vec<OwnQuestion> {
        let counts = |question: &&OwnQuestion| {
            let own = self.says.named(&question.field);
            own.is_some_and(|own| own.counts)
        };
        self.asked.iter().filter(counts).cloned().collect()
    }

    /// Nobody of this project is in the answer to the same question from another place.
    async fn hides_from(&self, workspace: &Workspace, project: ProjectId) {
        let named = OwnPeople::These(self.people.clone());
        for (whom, asked) in [(named, self.asked.clone()), (whole(), self.counted())] {
            for questions in asked.chunks(MAX_OWN_QUESTIONS) {
                let asked = AskOwnFields {
                    project,
                    ..self.question(questions.to_vec(), whom.clone())
                };
                let answers = self.bench.ask(workspace, asked).await;
                let answers = answers.expect("an answer");
                assert!(answers.held.iter().all(Vec::is_empty), "{answers:?}");
            }
        }
    }
}

const fn whole() -> OwnPeople {
    OwnPeople::Everybody {
        after: None,
        limit: MAX_OWN_PAGE,
    }
}

fn sorted(people: &[ContactId]) -> Vec<ContactId> {
    let mut people = people.to_vec();
    people.sort_unstable();
    people
}

/// Values of a kind, on both sides of what the tests ask. Every second one is about the same thing, so among those there is
/// one for each test.
fn values_of(kind: &FieldKind, ids: &[Uuid]) -> Vec<FactValue> {
    let day = |days: i64| FactValue::Day((TEST_NOW - Duration::days(days)).date());
    let text = |text: &str| FactValue::Text(text.to_owned());
    match kind {
        FieldKind::Day => [0, 6, 7, 8, -1, 0, 40].map(day).to_vec(),
        FieldKind::YesOrNo => [true, false].map(FactValue::YesOrNo).to_vec(),
        FieldKind::Choice(choices) => {
            let choices = choices.iter().map(|one| one.value.clone());
            choices.map(FactValue::Choice).collect()
        }
        FieldKind::Id => {
            let ids = ids.iter().map(ToString::to_string);
            ids.map(FactValue::Choice).collect()
        }
        FieldKind::Number | FieldKind::Cents | FieldKind::Score => {
            [51, 100, 50, 0, 49].map(FactValue::Number).to_vec()
        }
        FieldKind::Text => {
            let known = ["Café Morgenrot", "100% Segel_AG", "Magazin AG"];
            let [cafe, sails, press] = known.map(text);
            vec![cafe, text("Segel"), sails, text("Verlag"), press]
        }
    }
}

/// The questions about a field: every test it declares, with something it holds for.
fn tests_of(own: &OwnField, ids: &[Uuid]) -> Vec<RuleTest> {
    let chosen: Vec<String> = values_of(&own.field.kind, ids)
        .into_iter()
        .filter_map(|value| match value {
            FactValue::Choice(chosen) => Some(chosen),
            _ => None,
        })
        .collect();
    let week_ago = (TEST_NOW - Duration::days(7)).date();
    let text = str::to_owned;
    let tests = own.tests.iter().flat_map(|test| match test {
        OwnTest::Known => vec![RuleTest::Known],
        OwnTest::Is => vec![RuleTest::Is(text("CAFE\u{301} morgenrot"))],
        OwnTest::IsOneOf => {
            let names = ["magazin ag", "nobody"].map(str::to_owned);
            vec![RuleTest::IsOneOf(names.to_vec())]
        }
        OwnTest::Contains => ["% segel_a", " AG", "MORGEN"]
            .map(|part| RuleTest::Contains(part.to_owned()))
            .to_vec(),
        OwnTest::StartsWith => vec![RuleTest::StartsWith(text("café "))],
        OwnTest::AnyOf => {
            let first = chosen.iter().take(1).cloned().collect();
            vec![RuleTest::AnyOf(first), RuleTest::AnyOf(chosen.clone())]
        }
        OwnTest::Equals => vec![RuleTest::Equals(50)],
        OwnTest::MoreThan => vec![RuleTest::MoreThan(50)],
        OwnTest::LessThan => vec![RuleTest::LessThan(50)],
        OwnTest::Before => vec![RuleTest::Before(week_ago)],
        OwnTest::After => vec![RuleTest::After(week_ago)],
        OwnTest::InLastDays => [7, 30].map(RuleTest::InLastDays).to_vec(),
        OwnTest::IsYes => [true, false].map(RuleTest::IsYes).to_vec(),
    });
    tests.collect()
}

/// Every test of every field holds for the people it holds for in the fake, at different moments. Each of them holds for
/// somebody and not for everybody, so a bench that notes nothing is found out.
pub async fn answering(bench: &impl Bench) {
    let desk = Desk::new(bench).await;
    assert!(!desk.asked.is_empty(), "the module has fields");
    let evening = TEST_NOW + Duration::hours(14);
    let moments: [OffsetDateTime; 3] = [
        TEST_NOW,
        // The clock over there says the next day, and it is the same one in UTC.
        evening.to_offset(time::macros::offset!(+2)),
        TEST_NOW + Duration::days(12),
    ];
    for questions in desk.questions() {
        for now in moments {
            let whom = OwnPeople::These(desk.people.clone());
            let asked = AskOwnFields {
                now,
                ..desk.question(questions.to_vec(), whom)
            };
            let answers = desk.answers_like_the_fake(asked).await;
            assert_eq!(answers.next, None, "all of them were named");
            for (question, held) in questions.iter().zip(&answers.held) {
                let is_telling = (1..desk.people.len()).contains(&held.len());
                assert!(now != TEST_NOW || is_telling, "{question:?} says nothing");
            }
        }
        let mut turned = questions.to_vec();
        turned.reverse();
        let whom = OwnPeople::These(desk.people.clone());
        desk.answers_like_the_fake(desk.question(turned, whom))
            .await;
    }
}

/// Only those who were named are answered, and somebody nobody knows is nobody. Without a question or without people the
/// answer is empty.
pub async fn naming(bench: &impl Bench) {
    let desk = Desk::new(bench).await;
    let stranger = ContactId(CountedIds::nth(0xFFFF_0001));
    let some = desk.people.iter().copied().step_by(2);
    let some: Vec<ContactId> = some.chain([stranger, stranger]).collect();
    for questions in desk.questions() {
        for whom in [some.clone(), Vec::new(), vec![stranger; MAX_OWN_IDS]] {
            let asked = desk.question(questions.to_vec(), OwnPeople::These(whom));
            desk.answers_like_the_fake(asked).await;
        }
    }
    let nothing = desk.question(Vec::new(), OwnPeople::These(some));
    assert_eq!(desk.ask(nothing).await, OwnAnswers::default());
}

/// Whoever reads everybody page by page finds the same people as whoever names them all, whatever the size of a page. A
/// page never leaves somebody out for one question because another one had more people.
pub async fn paging(bench: &impl Bench) {
    let desk = Desk::new(bench).await;
    for questions in desk.counted().chunks(MAX_OWN_QUESTIONS) {
        let whom = OwnPeople::These(desk.people.clone());
        let named = desk.ask(desk.question(questions.to_vec(), whom)).await;
        let named = named
            .held
            .into_iter()
            .map(|people| people.into_iter().collect());
        let named: Vec<BTreeSet<ContactId>> = named.collect();
        for limit in [1, 2, 3, MAX_OWN_PAGE] {
            assert_eq!(desk.read(questions, limit).await, named, "pages of {limit}");
        }
    }
}

/// Another project and another workspace hear nothing, also when they know the ids. Somebody both projects know is
/// answered by what the one knows that asks.
pub async fn keeping_apart(bench: &impl Bench) {
    let desk = Desk::new(bench).await;
    let [acme, birch] = two_workspaces();
    let third = bench.add_project(&acme).await;
    desk.hides_from(&acme, third).await;
    let theirs = bench.add_project(&birch).await;
    desk.hides_from(&birch, theirs).await;
    desk.hides_from(&birch, desk.project).await;
    for questions in desk.questions() {
        let there = AskOwnFields {
            project: desk.other,
            ..desk.question(questions.to_vec(), OwnPeople::These(desk.people.clone()))
        };
        desk.answers_like_the_fake(there).await;
    }
}

/// Whoever was erased in one project is in no answer there any more, and in the other one as before. Erased in the whole
/// workspace they are in none.
pub async fn erasing(bench: &impl Bench) {
    let mut desk = Desk::new(bench).await;
    let mut fields = desk.says.fields.iter().map(|own| &own.field);
    let shared = fields.find(|field| !field.has_about && field.kind != FieldKind::Id);
    if let Some(field) = shared {
        // Everybody is known in the other project too.
        let value = KnownValue {
            field: field.name.clone(),
            about: None,
            value: values_of(&field.kind, &[]).remove(0),
        };
        for contact in desk.people.clone() {
            desk.note(desk.other, contact, std::slice::from_ref(&value))
                .await;
        }
    }
    for from in [Some(desk.project), None] {
        let gone = desk.people.iter().copied().step_by(2);
        for contact in gone.collect::<Vec<_>>() {
            bench.erase(&desk.workspace, contact, from).await;
            desk.right.erase(desk.workspace.id, contact, from);
        }
        for project in [desk.project, desk.other] {
            for questions in desk.questions() {
                let whom = OwnPeople::These(desk.people.clone());
                let asked = AskOwnFields {
                    project,
                    ..desk.question(questions.to_vec(), whom)
                };
                desk.answers_like_the_fake(asked).await;
            }
        }
        // The next round takes the others.
        desk.people.remove(0);
    }
}

/// A question the module does not know is a mistake of whoever asks, never an answer.
pub async fn refusing(bench: &impl Bench) {
    let desk = Desk::new(bench).await;
    let right = desk.asked[0].clone();
    let these = || OwnPeople::These(desk.people.clone());
    let unknown = OwnQuestion {
        field: format!("{}-lost", right.field).parse().expect("a name"),
        ..right.clone()
    };
    let composed = OwnQuestion {
        test: RuleTest::NotKnown,
        ..right.clone()
    };
    let pages = [0, MAX_OWN_PAGE + 1].map(|limit| OwnPeople::Everybody { after: None, limit });
    let [no_page, long_page] = pages;
    let crowd = vec![desk.people[0]; MAX_OWN_IDS + 1];
    let mut wrong = vec![
        desk.question(vec![unknown], these()),
        desk.question(vec![composed], these()),
        desk.question(vec![right.clone()], no_page),
        desk.question(vec![right.clone()], long_page),
        desk.question(vec![right.clone()], OwnPeople::These(crowd)),
        desk.question(vec![right.clone(); MAX_OWN_QUESTIONS + 1], these()),
    ];
    let about_nothing = desk.says.fields.iter().find(|own| !own.field.has_about);
    if let Some(own) = about_nothing {
        let question = OwnQuestion {
            field: own.field.name.clone(),
            about: Some(CountedIds::nth(5)),
            test: RuleTest::Known,
        };
        wrong.push(desk.question(vec![question], these()));
    }
    let one_by_one = desk.says.fields.iter().find(|own| !own.counts);
    if let Some(own) = one_by_one {
        let mut questions = desk.asked.iter();
        let question = questions.find(|one| one.field == own.field.name);
        let question = question.expect("a question about each field").clone();
        wrong.push(desk.question(vec![question], whole()));
    }
    for asked in wrong {
        let answer = bench.ask(&desk.workspace, asked.clone()).await;
        let mistake = answer.expect_err("no answer");
        assert_eq!(mistake.code, "wrong_question", "{:?}", asked.asked);
    }
}
