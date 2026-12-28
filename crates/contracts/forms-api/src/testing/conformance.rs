// SPDX-License-Identifier: Apache-2.0
//! What every implementation of this contract holds to. The module and the fake run the same suite:
//!
//! ```ignore
//! #[tokio::test]
//! async fn the_public_sees_what_the_others_are_told() {
//!     conformance::listing(&ModuleBench::new().await).await;
//! }
//! ```
//!
//! Each function wants a bench of its own, without any form.

use std::slice;
use std::sync::Arc;

use async_trait::async_trait;
use ever_pinler_core::actor::Actor;
use ever_pinler_core::contract::Call;
use ever_pinler_core::id::ContactId;
use ever_pinler_core::language::Language;
use ever_pinler_core::principal::Workspace;
use ever_pinler_projects_api::ProjectId;
use ever_pinler_subscribers_api::AudienceId;
use ever_pinler_test_utils::{CountedIds, TEST_NOW, call_in, two_workspaces};
use time::{Date, Duration};

use super::fake::{AnswerIs, NewForm, plain_answer};
use crate::{
    AnsweredField, AnsweredValue, Arrival, AskFigures, ChoiceField, ChoiceName, Form, FormAnswer,
    FormAnswerId, FormAnswers, FormFigures, FormId, FormOrVersion, FormState, ListForms,
    MAX_ANSWERS, MAX_FIGURES, Measured, NotMeasured, ReadAnswers, WhereToJoin, form_not_found,
};

/// What a suite needs of the thing it tests: its service, and what stands around it.
#[async_trait]
pub trait Bench: Send + Sync {
    /// The service.
    fn forms(&self) -> Arc<dyn FormAnswers>;

    /// Makes a project in this workspace, and the workspace when it is not there.
    async fn add_project(&self, workspace: &Workspace) -> ProjectId;

    /// Makes a form with one language, English. One that ever opened has version 1.
    async fn add_form(&self, workspace: &Workspace, project: ProjectId, new: NewForm) -> FormId;

    /// The page of a form was given out so many times on this day.
    async fn show(&self, workspace: &Workspace, form: FormId, day: Date, times: u64);

    /// This answer came in. Its id is given by the bench. A person it names is there already.
    async fn add_answer(
        &self,
        workspace: &Workspace,
        is: AnswerIs,
        answer: FormAnswer,
    ) -> FormAnswerId;

    /// Somebody who may read what people wrote.
    async fn reader(&self, workspace: &Workspace) -> Actor;

    /// Somebody who may not.
    async fn stranger(&self, workspace: &Workspace) -> Actor;
}

/// A project of Acme, with what the steps below need.
struct Desk<'a, B> {
    bench: &'a B,
    forms: Arc<dyn FormAnswers>,
    acme: Workspace,
    birch: Workspace,
    project: ProjectId,
    call: Call,
}

fn form(name: &str, state: FormState) -> NewForm {
    NewForm {
        name: name.to_owned(),
        state,
        asks_for_an_address: false,
        audiences: Vec::new(),
        choices: Vec::new(),
        on_your_site_only: false,
    }
}

fn audience(number: u64) -> AudienceId {
    AudienceId(CountedIds::nth(0xA0D_0000 + number))
}

fn arrival() -> Arrival {
    let marks = [("source", "march-news"), ("medium", "email")];
    let marks = marks.map(|(name, value)| (name.to_owned(), value.to_owned()));
    Arrival {
        marks: marks.into_iter().collect(),
        host: Some("news.example".to_owned()),
        path: Some("/f/ask-0123456789".to_owned()),
    }
}

impl<'a, B: Bench> Desk<'a, B> {
    async fn new(bench: &'a B) -> Self {
        let [acme, birch] = two_workspaces();
        Self {
            bench,
            forms: bench.forms(),
            project: bench.add_project(&acme).await,
            call: call_in(&acme),
            acme,
            birch,
        }
    }

    async fn add(&self, new: NewForm) -> FormId {
        self.bench.add_form(&self.acme, self.project, new).await
    }

    async fn answer(&self, is: AnswerIs, answer: FormAnswer) -> FormAnswerId {
        self.bench.add_answer(&self.acme, is, answer).await
    }

    async fn list(&self) -> Vec<Form> {
        let wanted = ListForms {
            project: self.project,
        };
        self.forms
            .forms(&self.call, wanted)
            .await
            .expect("an answer")
    }

    async fn read(&self, answers: Vec<FormAnswerId>, reader: Option<Actor>) -> Vec<FormAnswer> {
        let asked = ReadAnswers {
            project: self.project,
            answers,
            values_for: reader,
        };
        self.forms.read(&self.call, asked).await.expect("an answer")
    }

    fn figures_of(&self, of: Vec<FormOrVersion>) -> AskFigures {
        AskFigures {
            project: self.project,
            of,
            from: TEST_NOW.date(),
            until: TEST_NOW.date() + Duration::DAY,
        }
    }

    async fn figures(&self, form: FormId, version: Option<u32>) -> FormFigures {
        let of = FormOrVersion { form, version };
        let found = self
            .forms
            .figures(&self.call, self.figures_of(vec![of]))
            .await;
        found.expect("an answer").expect("the form").remove(0)
    }

    async fn where_to_join(&self, audience: AudienceId) -> Option<FormId> {
        let asked = WhereToJoin {
            project: self.project,
            audience,
        };
        let found = self.forms.open_for(&self.call, asked).await;
        found.expect("an answer").map(|open| open.form)
    }
}

/// The forms of a project come with what the public can do with them.
pub async fn listing(bench: &impl Bench) {
    let desk = Desk::new(bench).await;
    let draft = desk.add(form("Survey", FormState::Draft)).await;
    let choices = vec![ChoiceField {
        field: "topic".to_owned(),
        label: "What is it about?".to_owned(),
        choices: ["Prices", "Something else"]
            .map(|label| ChoiceName {
                id: label.to_lowercase().replace(' ', "-"),
                label: label.to_owned(),
            })
            .into(),
    }];
    let ask = NewForm {
        asks_for_an_address: true,
        audiences: vec![audience(1)],
        choices: choices.clone(),
        ..form("Ask us", FormState::Open)
    };
    let ask = desk.add(ask).await;
    let elsewhere = bench.add_project(&desk.acme).await;
    let other = form("Of another project", FormState::Open);
    bench.add_form(&desk.acme, elsewhere, other).await;

    let found = desk.list().await;
    let ids: Vec<FormId> = found.iter().map(|one| one.id).collect();
    assert_eq!(ids, [ask, draft], "the newest first");
    let [open, draft] = found.as_slice() else {
        unreachable!("two were counted");
    };
    assert_eq!(
        (open.name.as_str(), open.state),
        ("Ask us", FormState::Open)
    );
    assert_eq!((open.version, open.asks_for_an_address), (Some(1), true));
    assert!(
        open.address
            .as_deref()
            .is_some_and(|one| one.starts_with("https://"))
    );
    assert_eq!(
        (&open.audiences, &open.choices),
        (&vec![audience(1)], &choices)
    );
    assert_eq!(open.keeps_months, 24);
    let languages: Vec<&str> = open.languages.iter().map(Language::as_str).collect();
    assert_eq!(languages, ["en"]);
    assert_eq!((draft.version, draft.address.as_ref()), (None, None));
    assert!(!draft.asks_for_an_address);
}

/// An answer says when it came, from whom and from where. Its words are for those who may see people.
pub async fn reading(bench: &impl Bench) {
    let desk = Desk::new(bench).await;
    let ask = desk.add(form("Ask us", FormState::Open)).await;
    let sent = FormAnswer {
        contact: Some(ContactId(CountedIds::nth(0xC0_0001))),
        arrival: Some(arrival()),
        values: Some(vec![AnsweredField {
            field: "message".to_owned(),
            label: "What do you want to know?".to_owned(),
            value: AnsweredValue::Text("How much is it for ten?".to_owned()),
        }]),
        ..plain_answer(ask, TEST_NOW)
    };
    let first = desk.answer(AnswerIs::Honest, sent.clone()).await;
    let nameless = plain_answer(ask, TEST_NOW + Duration::HOUR);
    let second = desk.answer(AnswerIs::Honest, nameless).await;
    let spam = desk.answer(AnswerIs::Spam, sent.clone()).await;
    let test = desk.answer(AnswerIs::Test, sent.clone()).await;

    let nobody = FormAnswerId(CountedIds::nth(0xF_FFFF));
    let found = desk
        .read(vec![second, spam, nobody, test, first], None)
        .await;
    let ids: Vec<FormAnswerId> = found.iter().map(|one| one.id).collect();
    assert_eq!(
        ids,
        [second, first],
        "in the order in which they were asked for"
    );
    let expected = FormAnswer {
        id: first,
        values: None,
        ..sent.clone()
    };
    assert_eq!(found[1], expected);
    assert_eq!((found[0].contact, found[0].arrival.as_ref()), (None, None));

    let stranger = bench.stranger(&desk.acme).await;
    let found = desk.read(vec![first], Some(stranger)).await;
    assert_eq!(
        found.as_slice(),
        slice::from_ref(&expected),
        "without a word of it"
    );
    let reader = bench.reader(&desk.acme).await;
    let found = desk.read(vec![first], Some(reader)).await;
    let with_words = FormAnswer {
        values: sent.values,
        ..expected
    };
    assert_eq!(found, [with_words]);

    let crowd = ReadAnswers {
        project: desk.project,
        answers: vec![first; MAX_ANSWERS + 1],
        values_for: None,
    };
    let refused = desk.forms.read(&desk.call, crowd).await;
    assert_eq!(refused.expect_err("too many").code, "too_many");
}

/// Each number is a number, or the reason why there is none.
pub async fn counting(bench: &impl Bench) {
    let desk = Desk::new(bench).await;
    let ask = desk.add(form("Ask us", FormState::Closed)).await;
    let other = desk.add(form("Another one", FormState::Open)).await;
    let today = TEST_NOW.date();
    for (form, day, times) in [
        (ask, today - Duration::DAY, 1_000),
        (ask, today, 40),
        (ask, today + Duration::DAY, 2),
        (ask, today + Duration::days(2), 1_000),
        (other, today, 7),
    ] {
        bench.show(&desk.acme, form, day, times).await;
    }
    for (is, at) in [
        (AnswerIs::Honest, TEST_NOW),
        (AnswerIs::Honest, TEST_NOW + Duration::DAY),
        (AnswerIs::Honest, TEST_NOW - Duration::days(2)),
        (AnswerIs::Spam, TEST_NOW),
        (AnswerIs::Test, TEST_NOW),
    ] {
        desk.answer(is, plain_answer(ask, at)).await;
    }
    let found = desk.figures(ask, None).await;
    let expected = FormFigures {
        of: FormOrVersion {
            form: ask,
            version: None,
        },
        shown: Measured::Number(42),
        filled_in: Measured::Number(2),
        looked_like_spam: Measured::Number(1),
    };
    assert_eq!(found, expected, "from the first day to the last");
    assert_eq!(desk.figures(ask, Some(1)).await.shown, Measured::Number(42));
    let of_no_version = desk.figures(ask, Some(9)).await;
    assert_eq!(of_no_version.shown, Measured::Number(0));

    let draft = desk.add(form("Survey", FormState::Draft)).await;
    let found = desk.figures(draft, None).await;
    let never = Measured::Not(NotMeasured::NeverOpened);
    assert_eq!((found.shown, found.filled_in), (never, never));
    let on_site = NewForm {
        on_your_site_only: true,
        ..form("On our site", FormState::Open)
    };
    let on_site = desk.add(on_site).await;
    let found = desk.figures(on_site, None).await;
    assert_eq!(found.shown, Measured::Not(NotMeasured::YourSiteShowsIt));
    assert_eq!(
        found.filled_in,
        Measured::Number(0),
        "nobody did, and that is known"
    );

    let of = |form: FormId| FormOrVersion {
        form,
        version: None,
    };
    let both = desk.figures_of(vec![of(other), of(ask)]);
    let both = desk
        .forms
        .figures(&desk.call, both)
        .await
        .expect("an answer")
        .expect("both");
    let shown: Vec<Measured> = both.iter().map(|one| one.shown).collect();
    assert_eq!(
        shown,
        [Measured::Number(7), Measured::Number(42)],
        "one for each, in order"
    );
    let nobody = desk.figures_of(vec![of(ask), of(FormId(CountedIds::nth(0xF_FFFF)))]);
    let refused = desk.forms.figures(&desk.call, nobody).await;
    assert_eq!(refused, Ok(Err(form_not_found())));
    let crowd = desk.figures_of(vec![of(ask); MAX_FIGURES + 1]);
    let refused = desk.forms.figures(&desk.call, crowd).await;
    assert_eq!(refused.expect_err("too many").code, "too_many");
}

/// People are led only to a form that takes them now.
pub async fn joining(bench: &impl Bench) {
    let desk = Desk::new(bench).await;
    let with = |name: &str, state: FormState| NewForm {
        audiences: vec![audience(1)],
        ..form(name, state)
    };
    for state in [
        FormState::Draft,
        FormState::WaitsForYes,
        FormState::Planned,
        FormState::Closed,
        FormState::Offline,
    ] {
        desk.add(with("Get our news", state)).await;
        assert_eq!(desk.where_to_join(audience(1)).await, None, "{state:?}");
    }
    desk.add(with("Get our news", FormState::Open)).await;
    let newer = desk.add(with("Get our news", FormState::Open)).await;
    desk.add(form("Without news", FormState::Open)).await;
    assert_eq!(desk.where_to_join(audience(1)).await, Some(newer));
    assert_eq!(desk.where_to_join(audience(2)).await, None);
    let elsewhere = WhereToJoin {
        project: bench.add_project(&desk.acme).await,
        audience: audience(1),
    };
    let found = desk.forms.open_for(&desk.call, elsewhere).await;
    assert_eq!(found, Ok(None), "of another project");
}

/// Another workspace learns nothing of these forms.
pub async fn keeping_apart(bench: &impl Bench) {
    let desk = Desk::new(bench).await;
    let ask = NewForm {
        audiences: vec![audience(1)],
        ..form("Ask us", FormState::Open)
    };
    let ask = desk.add(ask).await;
    let answer = desk
        .answer(AnswerIs::Honest, plain_answer(ask, TEST_NOW))
        .await;
    let there = call_in(&desk.birch);
    let project = desk.project;
    let listed = desk.forms.forms(&there, ListForms { project }).await;
    assert_eq!(listed, Ok(Vec::new()));
    let asked = ReadAnswers {
        project,
        answers: vec![answer],
        values_for: None,
    };
    assert_eq!(desk.forms.read(&there, asked).await, Ok(Vec::new()));
    let of = FormOrVersion {
        form: ask,
        version: None,
    };
    let counted = desk.forms.figures(&there, desk.figures_of(vec![of])).await;
    assert_eq!(counted, Ok(Err(form_not_found())));
    let asked = WhereToJoin {
        project,
        audience: audience(1),
    };
    assert_eq!(desk.forms.open_for(&there, asked).await, Ok(None));
    assert_eq!(desk.list().await.len(), 1, "it is still there for its own");
}
