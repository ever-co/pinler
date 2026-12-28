// SPDX-License-Identifier: Apache-2.0
//! The fake passes the suite, and the suite notices each fault planted into it.

use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use async_trait::async_trait;
use ever_pinler_core::actor::Actor;
use ever_pinler_core::contract::{Answer, Call};
use ever_pinler_core::name::ModuleId;
use ever_pinler_core::principal::Workspace;
use ever_pinler_core::problem::Problem;
use ever_pinler_forms_api::testing::conformance::{self, Bench};
use ever_pinler_forms_api::testing::{AnswerIs, FakeForms, NewAnswer, NewForm};
use ever_pinler_forms_api::{
    AnsweredValue, AskFigures, Form, FormAnswer, FormAnswerId, FormAnswers, FormFigures, FormId,
    FormState, ListForms, MAX_ANSWERS, MAX_FIGURES, Measured, OpenForm, ReadAnswers, WhereToJoin,
};
use ever_pinler_projects_api::ProjectId;
use ever_pinler_test_utils::{CountedIds, TEST_NOW, call_in, two_workspaces};
use time::{Date, Duration};

/// What a careless implementation could get wrong.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Fault {
    None,
    ShowsTheOldestFirst,
    TellsTheAddressOfADraft,
    ForgetsTheChoices,
    ReadsOutToAnybody,
    ReadsOutToNobody,
    MixesTheOrder,
    ForgetsWhereTheyCameFrom,
    TakesAnyNumber,
    SaysZeroForNotMeasured,
    ForgetsTheLastDay,
    CountsSpamAsFilledIn,
    MixesTheFigures,
    LeavesUnknownFormsOut,
    LeadsToTheOldest,
    MixesWorkspaces,
}

struct Forms {
    inner: FakeForms,
    fault: Fault,
}

impl Forms {
    fn call(&self, call: &Call) -> Call {
        if self.fault == Fault::MixesWorkspaces {
            return call_in(&two_workspaces()[0]);
        }
        call.clone()
    }
}

#[async_trait]
impl FormAnswers for Forms {
    async fn forms(&self, call: &Call, wanted: ListForms) -> Answer<Vec<Form>> {
        let mut found = self.inner.forms(&self.call(call), wanted).await?;
        if self.fault == Fault::ShowsTheOldestFirst {
            found.reverse();
        }
        for one in &mut found {
            match self.fault {
                Fault::TellsTheAddressOfADraft => one.address = Some("https://a.example".into()),
                Fault::ForgetsTheChoices => one.choices.clear(),
                _ => {}
            }
        }
        Ok(found)
    }

    async fn read(&self, call: &Call, mut asked: ReadAnswers) -> Answer<Vec<FormAnswer>> {
        match self.fault {
            Fault::ReadsOutToAnybody => asked.values_for = Some(reader()),
            Fault::ReadsOutToNobody => asked.values_for = None,
            Fault::TakesAnyNumber => asked.answers.truncate(MAX_ANSWERS),
            _ => {}
        }
        let mut found = self.inner.read(&self.call(call), asked).await?;
        match self.fault {
            Fault::MixesTheOrder => found.sort_by_key(|one| one.id),
            Fault::ForgetsWhereTheyCameFrom => {
                for one in &mut found {
                    one.arrival = None;
                }
            }
            _ => {}
        }
        Ok(found)
    }

    async fn figures(
        &self,
        call: &Call,
        mut asked: AskFigures,
    ) -> Answer<Result<Vec<FormFigures>, Problem>> {
        match self.fault {
            Fault::TakesAnyNumber => asked.of.truncate(MAX_FIGURES),
            Fault::ForgetsTheLastDay => asked.until -= Duration::DAY,
            _ => {}
        }
        let found = self.inner.figures(&self.call(call), asked).await?;
        if self.fault == Fault::LeavesUnknownFormsOut {
            return Ok(Ok(found.unwrap_or_default()));
        }
        Ok(found.map(|mut found| {
            if self.fault == Fault::MixesTheFigures {
                found.reverse();
            }
            for one in &mut found {
                match (self.fault, one.shown) {
                    (Fault::SaysZeroForNotMeasured, Measured::Not(_)) => {
                        one.shown = Measured::Number(0);
                    }
                    (Fault::CountsSpamAsFilledIn, _) => {
                        let spam = one.looked_like_spam.number().unwrap_or_default();
                        let honest = one.filled_in.number().unwrap_or_default();
                        one.filled_in = Measured::Number(spam + honest);
                    }
                    _ => {}
                }
            }
            found
        }))
    }

    async fn open_for(&self, call: &Call, asked: WhereToJoin) -> Answer<Option<OpenForm>> {
        let call = self.call(call);
        if self.fault != Fault::LeadsToTheOldest {
            return self.inner.open_for(&call, asked).await;
        }
        let project = asked.project;
        let forms = self.inner.forms(&call, ListForms { project }).await?;
        let mut oldest_first = forms.into_iter().rev();
        let found = oldest_first
            .find(|one| one.state == FormState::Open && one.audiences.contains(&asked.audience));
        Ok(found.and_then(|one| {
            Some(OpenForm {
                form: one.id,
                name: one.name,
                address: one.address?,
            })
        }))
    }
}

fn reader() -> Actor {
    Actor::LocalOwner
}

struct FakeBench {
    inner: FakeForms,
    fault: Fault,
    projects: AtomicU64,
}

impl FakeBench {
    fn with(fault: Fault) -> Self {
        let inner = FakeForms::default();
        inner.let_read(&reader());
        Self {
            inner,
            fault,
            projects: AtomicU64::new(0),
        }
    }
}

#[async_trait]
impl Bench for FakeBench {
    fn forms(&self) -> Arc<dyn FormAnswers> {
        Arc::new(Forms {
            inner: self.inner.clone(),
            fault: self.fault,
        })
    }

    async fn add_project(&self, _: &Workspace) -> ProjectId {
        let count = self.projects.fetch_add(1, Ordering::SeqCst);
        ProjectId(CountedIds::nth(0x9A0_0000 + count))
    }

    async fn add_form(&self, workspace: &Workspace, project: ProjectId, new: NewForm) -> FormId {
        self.inner.add_form(workspace.id, project, new)
    }

    async fn show(&self, _: &Workspace, form: FormId, day: Date, times: u64) {
        self.inner.show(form, day, times);
    }

    async fn add_answer(
        &self,
        workspace: &Workspace,
        is: AnswerIs,
        answer: FormAnswer,
    ) -> FormAnswerId {
        self.inner
            .add_answer(workspace.id, NewAnswer { is, answer })
    }

    async fn reader(&self, _: &Workspace) -> Actor {
        reader()
    }

    async fn stranger(&self, _: &Workspace) -> Actor {
        Actor::Module(ModuleId::from_static("chat"))
    }
}

/// Runs every case with this fault, and answers the names of those that failed.
async fn failed(fault: Fault) -> Vec<&'static str> {
    macro_rules! run {
        ($($case:ident),+ $(,)?) => {{
            let mut failed = Vec::new();
            $(
                let bench = FakeBench::with(fault);
                let case = tokio::spawn(async move { conformance::$case(&bench).await });
                if case.await.is_err() {
                    failed.push(stringify!($case));
                }
            )+
            failed
        }};
    }
    run!(listing, reading, counting, joining, keeping_apart)
}

#[tokio::test]
async fn the_fake_passes_the_suite() {
    assert_eq!(failed(Fault::None).await, [] as [&str; 0]);
}

#[tokio::test]
async fn the_suite_notices_every_planted_fault() {
    let table = [
        (Fault::ShowsTheOldestFirst, "listing"),
        (Fault::TellsTheAddressOfADraft, "listing"),
        (Fault::ForgetsTheChoices, "listing"),
        (Fault::ReadsOutToAnybody, "reading"),
        (Fault::ReadsOutToNobody, "reading"),
        (Fault::MixesTheOrder, "reading"),
        (Fault::ForgetsWhereTheyCameFrom, "reading"),
        (Fault::TakesAnyNumber, "reading"),
        (Fault::TakesAnyNumber, "counting"),
        (Fault::SaysZeroForNotMeasured, "counting"),
        (Fault::ForgetsTheLastDay, "counting"),
        (Fault::CountsSpamAsFilledIn, "counting"),
        (Fault::MixesTheFigures, "counting"),
        (Fault::LeavesUnknownFormsOut, "counting"),
        (Fault::LeadsToTheOldest, "joining"),
        (Fault::MixesWorkspaces, "keeping_apart"),
    ];
    for (fault, case) in table {
        let failed = failed(fault).await;
        assert!(
            failed.contains(&case),
            "{fault:?} fails {failed:?}, not {case}"
        );
    }
}

#[tokio::test]
async fn a_file_fills_the_fake() {
    let [acme, _] = two_workspaces();
    let project = ProjectId(CountedIds::nth(0x9A0_0000));
    let forms = FakeForms::from_file(acme.id, project, include_str!("forms.json"));
    forms.let_read(&reader());
    let call = call_in(&acme);
    let listed = forms
        .forms(&call, ListForms { project })
        .await
        .expect("an answer");
    let names: Vec<&str> = listed.iter().map(|one| one.name.as_str()).collect();
    assert_eq!(names, ["Get our news", "Ask for a demo"]);

    let asked = AskFigures {
        project,
        of: vec![ever_pinler_forms_api::FormOrVersion {
            form: listed[1].id,
            version: None,
        }],
        from: TEST_NOW.date() - Duration::days(400),
        until: TEST_NOW.date() + Duration::days(400),
    };
    let figures = forms
        .figures(&call, asked)
        .await
        .expect("an answer")
        .expect("the form");
    let numbers = [
        figures[0].shown,
        figures[0].filled_in,
        figures[0].looked_like_spam,
    ];
    assert_eq!(numbers, [412, 1, 1].map(Measured::Number));

    let first = FormAnswerId(CountedIds::nth(0xA25_0000));
    let asked = ReadAnswers {
        project,
        answers: vec![first],
        values_for: Some(reader()),
    };
    let mut read = forms.read(&call, asked).await.expect("an answer");
    let values = read.remove(0).values.expect("the values");
    assert_eq!(
        values[0].value,
        AnsweredValue::Text("Ben Okafor".to_owned())
    );

    forms.take_for(first, AnswerIs::Spam);
    let asked = ReadAnswers {
        project,
        answers: vec![first],
        values_for: None,
    };
    assert_eq!(
        forms.read(&call, asked).await,
        Ok(Vec::new()),
        "it is spam after all"
    );
    forms.set_state(listed[0].id, FormState::Offline);
    let listed = forms
        .forms(&call, ListForms { project })
        .await
        .expect("an answer");
    assert_eq!(listed[0].state, FormState::Offline);
}
