// SPDX-License-Identifier: Apache-2.0
//! `forms` in memory.

use std::collections::BTreeSet;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use async_trait::async_trait;
use ever_pinler_core::actor::Actor;
use ever_pinler_core::contract::{Answer, Call};
use ever_pinler_core::id::WorkspaceId;
use ever_pinler_core::language::Language;
use ever_pinler_core::problem::Problem;
use ever_pinler_projects_api::ProjectId;
use ever_pinler_test_utils::CountedIds;
use serde::Deserialize;
use time::Date;

use crate::{
    AskFigures, ChoiceField, Form, FormAnswer, FormAnswerId, FormAnswers, FormFigures, FormId,
    FormOrVersion, FormState, ListForms, MAX_ANSWERS, MAX_FIGURES, MAX_FORMS, Measured,
    NotMeasured, OpenForm, ReadAnswers, WhereToJoin, at_most, form_not_found,
};

time::serde::format_description!(day, Date, "[year]-[month]-[day]");

/// A form somebody made. What is left out is what a new form has.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NewForm {
    /// Its name.
    pub name: String,
    /// Where it stands.
    pub state: FormState,
    /// Whether it asks for an address.
    #[serde(default)]
    pub asks_for_an_address: bool,
    /// The audiences people can join with it.
    #[serde(default)]
    pub audiences: Vec<ever_pinler_subscribers_api::AudienceId>,
    /// Its fields with choices.
    #[serde(default)]
    pub choices: Vec<ChoiceField>,
    /// Whether only the site of the project shows it.
    #[serde(default)]
    pub on_your_site_only: bool,
}

/// What an answer is taken for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum AnswerIs {
    /// From somebody.
    Honest,
    /// It looks like spam.
    Spam,
    /// Somebody of the team tried the form.
    Test,
}

/// An answer that came in. Its id is given by the fake.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NewAnswer {
    /// What it is taken for.
    pub is: AnswerIs,
    /// The answer. The values are what somebody reads who may.
    pub answer: FormAnswer,
}

#[derive(Debug, Clone)]
struct FormRow {
    workspace: WorkspaceId,
    project: ProjectId,
    on_your_site_only: bool,
    form: Form,
}

#[derive(Debug, Default)]
struct State {
    /// The newest last.
    forms: Vec<FormRow>,
    answers: Vec<(WorkspaceId, NewAnswer)>,
    shown: Vec<(FormOrVersion, Date, u64)>,
    readers: BTreeSet<String>,
}

/// The forms without a database. A copy shares the same forms.
#[derive(Debug, Clone, Default)]
pub struct FakeForms {
    state: Arc<Mutex<State>>,
}

/// A file with the forms of one project.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct FormsFile {
    forms: Vec<FormOfFile>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct FormOfFile {
    form: NewForm,
    /// How often it was shown, by day.
    #[serde(default)]
    shown: Vec<ShownOnDay>,
    #[serde(default)]
    answers: Vec<AnswerOfFile>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct ShownOnDay {
    #[serde(with = "day")]
    day: Date,
    times: u64,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct AnswerOfFile {
    is: AnswerIs,
    #[serde(with = "time::serde::rfc3339")]
    at: time::OffsetDateTime,
    #[serde(default)]
    contact: Option<ever_pinler_core::id::ContactId>,
    #[serde(default)]
    arrival: Option<crate::Arrival>,
    #[serde(default)]
    values: Vec<crate::AnsweredField>,
}

impl FakeForms {
    /// The forms of a file, in this project. `tests/forms.json` of this crate is one.
    pub fn from_file(workspace: WorkspaceId, project: ProjectId, file: &str) -> Self {
        let file: FormsFile = serde_json::from_str(file).expect("a file of forms");
        let fake = Self::default();
        for one in file.forms {
            let form = fake.add_form(workspace, project, one.form);
            for shown in one.shown {
                fake.show(form, shown.day, shown.times);
            }
            for answer in one.answers {
                let AnswerOfFile {
                    is,
                    at,
                    contact,
                    arrival,
                    values,
                } = answer;
                let answer = FormAnswer {
                    contact,
                    arrival,
                    values: Some(values),
                    ..plain_answer(form, at)
                };
                fake.add_answer(workspace, NewAnswer { is, answer });
            }
        }
        fake
    }

    /// Makes a form. One that ever opened has version 1 and an address.
    pub fn add_form(&self, workspace: WorkspaceId, project: ProjectId, new: NewForm) -> FormId {
        let mut state = self.state();
        let count = state.forms.len() as u64;
        let id = FormId(CountedIds::nth(0xF0A_0000 + count));
        let never_opened = matches!(new.state, FormState::Draft | FormState::WaitsForYes);
        let address = format!("https://pages.example/f/form-{count}");
        state.forms.push(FormRow {
            workspace,
            project,
            on_your_site_only: new.on_your_site_only,
            form: Form {
                id,
                name: new.name,
                state: new.state,
                version: (!never_opened).then_some(1),
                address: (!never_opened).then_some(address),
                languages: vec![english()],
                asks_for_an_address: new.asks_for_an_address,
                audiences: new.audiences,
                choices: new.choices,
                keeps_months: 24,
            },
        });
        id
    }

    /// Changes where a form stands.
    pub fn set_state(&self, form: FormId, to: FormState) {
        for row in &mut self.state().forms {
            if row.form.id == form {
                row.form.state = to;
            }
        }
    }

    /// The page of a form was given out so many times on a day, in its first version.
    pub fn show(&self, form: FormId, day: Date, times: u64) {
        let of = FormOrVersion {
            form,
            version: Some(1),
        };
        self.state().shown.push((of, day, times));
    }

    /// An answer came in. Its id is made here.
    pub fn add_answer(&self, workspace: WorkspaceId, mut new: NewAnswer) -> FormAnswerId {
        let mut state = self.state();
        let count = state.answers.len() as u64;
        let id = FormAnswerId(CountedIds::nth(0xA25_0000 + count));
        new.answer.id = id;
        state.answers.push((workspace, new));
        id
    }

    /// An answer turned out to be something else.
    pub fn take_for(&self, answer: FormAnswerId, is: AnswerIs) {
        for (_, row) in &mut self.state().answers {
            if row.answer.id == answer {
                row.is = is;
            }
        }
    }

    /// From now on this one may read what people wrote.
    pub fn let_read(&self, actor: &Actor) {
        self.state().readers.insert(format!("{actor:?}"));
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

fn english() -> Language {
    Language::parse("en").expect("a language")
}

/// An answer in English to the first version, without a person or a word.
pub(crate) fn plain_answer(form: FormId, at: time::OffsetDateTime) -> FormAnswer {
    FormAnswer {
        id: FormAnswerId(uuid::Uuid::nil()),
        form,
        version: 1,
        at,
        language: english(),
        contact: None,
        arrival: None,
        values: None,
    }
}

impl State {
    fn forms_of(
        &self,
        workspace: WorkspaceId,
        project: ProjectId,
    ) -> impl Iterator<Item = &FormRow> {
        let newest_first = self.forms.iter().rev();
        newest_first.filter(move |row| (row.workspace, row.project) == (workspace, project))
    }

    fn figures(&self, row: &FormRow, of: FormOrVersion, days: (Date, Date)) -> FormFigures {
        let is_of = |form: FormId, version: u32| {
            form == of.form && of.version.is_none_or(|wanted| wanted == version)
        };
        let count = |is: AnswerIs| {
            let answers = self.answers.iter().filter(|(_, one)| {
                let day = one.answer.at.to_offset(time::UtcOffset::UTC).date();
                one.is == is
                    && is_of(one.answer.form, one.answer.version)
                    && (days.0..=days.1).contains(&day)
            });
            Measured::Number(answers.count() as u64)
        };
        let shown = self.shown.iter().filter(|(shown, day, _)| {
            is_of(shown.form, shown.version.unwrap_or(1)) && (days.0..=days.1).contains(day)
        });
        let shown = Measured::Number(shown.map(|(_, _, times)| times).sum());
        if row.form.version.is_none() {
            let never = Measured::Not(NotMeasured::NeverOpened);
            return FormFigures {
                of,
                shown: never,
                filled_in: never,
                looked_like_spam: never,
            };
        }
        let not_shown_here = Measured::Not(NotMeasured::YourSiteShowsIt);
        FormFigures {
            of,
            shown: if row.on_your_site_only {
                not_shown_here
            } else {
                shown
            },
            filled_in: count(AnswerIs::Honest),
            looked_like_spam: count(AnswerIs::Spam),
        }
    }
}

#[async_trait]
impl FormAnswers for FakeForms {
    async fn forms(&self, call: &Call, wanted: ListForms) -> Answer<Vec<Form>> {
        let workspace = call.scope()?.workspace();
        let state = self.state();
        let forms = state.forms_of(workspace, wanted.project).take(MAX_FORMS);
        Ok(forms.map(|row| row.form.clone()).collect())
    }

    async fn read(&self, call: &Call, asked: ReadAnswers) -> Answer<Vec<FormAnswer>> {
        let workspace = call.scope()?.workspace();
        at_most(asked.answers.len(), MAX_ANSWERS)?;
        let state = self.state();
        let own: BTreeSet<FormId> = state
            .forms_of(workspace, asked.project)
            .map(|row| row.form.id)
            .collect();
        let reader = asked.values_for.as_ref().map(|actor| format!("{actor:?}"));
        let may_read = reader.is_some_and(|reader| state.readers.contains(&reader));
        let find = |id: &FormAnswerId| {
            let mut answers = state.answers.iter().map(|(_, one)| one);
            let found = answers.find(|one| one.answer.id == *id && one.is == AnswerIs::Honest)?;
            let mut answer = found.answer.clone();
            answer.values = answer.values.filter(|_| may_read);
            own.contains(&answer.form).then_some(answer)
        };
        Ok(asked.answers.iter().filter_map(find).collect())
    }

    async fn figures(
        &self,
        call: &Call,
        asked: AskFigures,
    ) -> Answer<Result<Vec<FormFigures>, Problem>> {
        let workspace = call.scope()?.workspace();
        at_most(asked.of.len(), MAX_FIGURES)?;
        let state = self.state();
        let figures = |of: &FormOrVersion| {
            let mut forms = state.forms_of(workspace, asked.project);
            let row = forms.find(|row| row.form.id == of.form)?;
            Some(state.figures(row, *of, (asked.from, asked.until)))
        };
        let all: Option<Vec<FormFigures>> = asked.of.iter().map(figures).collect();
        Ok(all.ok_or_else(form_not_found))
    }

    async fn open_for(&self, call: &Call, asked: WhereToJoin) -> Answer<Option<OpenForm>> {
        let workspace = call.scope()?.workspace();
        let state = self.state();
        let mut forms = state.forms_of(workspace, asked.project);
        let found = forms.find(|row| {
            row.form.state == FormState::Open && row.form.audiences.contains(&asked.audience)
        });
        Ok(found.and_then(|row| {
            Some(OpenForm {
                form: row.form.id,
                name: row.form.name.clone(),
                address: row.form.address.clone()?,
            })
        }))
    }
}
