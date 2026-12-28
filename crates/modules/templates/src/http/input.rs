// SPDX-License-Identifier: Apache-2.0
//! What the operations take.

use ever_pinler_core::language::Language;
use ever_pinler_core::problem::{FieldProblem, Problem};
use ever_pinler_templates_api::check_template;
use serde::{Deserialize, Deserializer};
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use super::views::KindView;
use crate::items::{Changes, Filter, View};
use crate::tables::kinds::StoredKind;

/// A new template.
#[derive(Debug, Clone, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[schema(as = CreateTemplateInput)]
pub(super) struct NewTemplate {
    /// No other template in use here has it.
    #[schema(min_length = 1, max_length = 120, extensions(("x-trim" = json!(true))))]
    pub(super) name: String,
    /// What it is for: one e-mail to many, one step of a series, or a letter to one person.
    pub(super) kind: OwnKind,
    /// For whoever looks for it later.
    #[serde(default)]
    #[schema(nullable = false, max_length = 500, extensions(("x-trim" = json!(true))))]
    pub(super) description: Option<String>,
    /// What it should bring about, in a word or two, such as launch. The list can be filtered by it.
    #[serde(default)]
    #[schema(nullable = false, min_length = 1, max_length = 60, extensions(("x-trim" = json!(true))))]
    pub(super) goal: Option<String>,
    /// The language it begins in, such as de or pt-BR. The language of the project when left out.
    #[serde(default)]
    #[schema(nullable = false, min_length = 2, max_length = 40)]
    pub(super) language: Option<String>,
}

/// The kinds a project makes itself. The texts of an audience are made on its page.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, ToSchema)]
#[serde(rename_all = "kebab-case")]
#[schema(as = OwnTemplateKind)]
pub(super) enum OwnKind {
    /// One e-mail to many.
    EMail,
    /// One step of a series.
    Step,
    /// A letter to one person.
    Letter,
}

impl From<OwnKind> for StoredKind {
    fn from(kind: OwnKind) -> Self {
        match kind {
            OwnKind::EMail => Self::EMail,
            OwnKind::Step => Self::Step,
            OwnKind::Letter => Self::Letter,
        }
    }
}

/// What changes about a template. A member left out keeps its value.
#[expect(
    clippy::option_option,
    reason = "a member left out stays as it is, and null clears it"
)]
#[derive(Debug, Clone, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[schema(as = UpdateTemplateInput)]
pub(super) struct TemplateChanges {
    /// The revision that was read. The change is refused when somebody else was faster.
    #[schema(minimum = 1)]
    pub(super) revision: i32,
    #[serde(default)]
    #[schema(nullable = false, min_length = 1, max_length = 120, extensions(("x-trim" = json!(true))))]
    pub(super) name: Option<String>,
    #[serde(default)]
    #[schema(nullable = false, max_length = 500, extensions(("x-trim" = json!(true))))]
    pub(super) description: Option<String>,
    /// Null takes the goal away.
    #[serde(default, deserialize_with = "present")]
    #[schema(value_type = Option<String>, min_length = 1, max_length = 60, extensions(("x-trim" = json!(true))))]
    pub(super) goal: Option<Option<String>>,
    /// The language that is taken where nobody asked for one that is there. The template has a text in it.
    #[serde(default)]
    #[schema(nullable = false, min_length = 2, max_length = 40)]
    pub(super) language: Option<String>,
}

/// The name of a copy.
#[derive(Debug, Clone, Default, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[schema(as = CopyTemplateInput)]
pub(super) struct CopyName {
    /// When it is left out, the copy of Launch is called Launch 2, or the next number that is free.
    #[serde(default)]
    #[schema(nullable = false, min_length = 1, max_length = 120, extensions(("x-trim" = json!(true))))]
    pub(super) name: Option<String>,
}

/// Templates of another project.
#[derive(Debug, Clone, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[schema(as = CopyTemplatesFromProjectInput)]
pub(super) struct FromProject {
    /// The project they are in now. It belongs to the same workspace.
    pub(super) from: Uuid,
    #[schema(min_items = 1, max_items = 100)]
    pub(super) templates: Vec<Uuid>,
}

/// Some templates of a project.
#[derive(Debug, Clone, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[schema(as = ChosenTemplatesInput)]
pub(super) struct Chosen {
    #[schema(min_items = 1, max_items = 100)]
    pub(super) templates: Vec<Uuid>,
}

/// When a template is deleted.
#[derive(Debug, Clone, Copy, Default, Deserialize, IntoParams)]
#[serde(rename_all = "camelCase")]
#[into_params(parameter_in = Query)]
pub(super) struct DeleteOnly {
    /// Only while it is as it was made. When somebody changed it, wrote in it or saved a version of it since, it stays, and
    /// the answer says so.
    #[serde(default)]
    pub(super) as_made: bool,
}

/// Which templates a list shows.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize, ToSchema)]
#[serde(rename_all = "kebab-case")]
#[schema(as = TemplateListView)]
pub(super) enum ListView {
    /// Every template of the project that is not archived.
    #[default]
    All,
    /// Those of them with a version that waits for a yes.
    Waiting,
    /// The texts that belong to an audience. They are changed on its page.
    Audience,
    /// The archived ones.
    Archived,
}

/// What somebody looks for.
#[derive(Debug, Clone, Default, Deserialize, IntoParams)]
#[serde(rename_all = "camelCase")]
#[into_params(parameter_in = Query)]
pub(super) struct ListFilter {
    /// Every template that is not archived when left out, or each of the chosen ones wherever it is.
    #[param(inline)]
    pub(super) view: Option<ListView>,
    /// Only these templates. One that is not there is left out, and the rest come all in one answer.
    #[param(min_items = 1, max_items = 100)]
    pub(super) templates: Option<Vec<Uuid>>,
    #[param(inline)]
    pub(super) kind: Option<KindView>,
    /// Only templates with a text in this language.
    #[param(max_length = 40)]
    pub(super) language: Option<String>,
    #[param(max_length = 60)]
    pub(super) goal: Option<String>,
    /// Words of the name or of the description.
    #[param(max_length = 200)]
    pub(super) search: Option<String>,
}

impl ListFilter {
    /// The question for the tables, or the refusal of a sign no text has.
    pub(super) fn checked(self) -> Result<Filter, Problem> {
        let mut wrong = Wrong::default();
        wrong.printable("language", self.language.as_deref());
        wrong.printable("goal", self.goal.as_deref());
        wrong.printable("search", self.search.as_deref());
        wrong.finish()?;
        let view = match self.view {
            Some(ListView::Waiting) => View::Waiting,
            Some(ListView::Audience) => View::OfOthers,
            Some(ListView::Archived) => View::Archived,
            None if self.templates.is_some() => View::Any,
            Some(ListView::All) | None => View::All,
        };
        let words = self.search.map(|words| words.trim().to_owned());
        Ok(Filter {
            view,
            kind: self.kind.map(Into::into),
            language: self.language,
            goal: self.goal,
            words: words.filter(|words| !words.is_empty()),
            chosen: self.templates,
        })
    }
}

/// What the rules of a body cannot say, a sentence for each place.
#[derive(Debug, Default)]
struct Wrong(Vec<FieldProblem>);

impl Wrong {
    fn add(&mut self, path: &str, message: impl Into<String>) {
        self.0.push(FieldProblem {
            path: path.to_owned(),
            message: message.into(),
        });
    }

    /// One line, without signs that no screen shows.
    fn printable(&mut self, path: &str, text: Option<&str>) {
        if text.is_some_and(|text| text.chars().any(char::is_control)) {
            self.add(path, "must be one line without control characters");
        }
    }

    fn lines(&mut self, path: &str, text: Option<&str>) {
        let is_wrong = |letter: char| letter.is_control() && letter != '\n' && letter != '\r';
        if text.is_some_and(|text| text.chars().any(is_wrong)) {
            self.add(path, "must have no control characters");
        }
    }

    fn finish(self) -> Result<(), Problem> {
        if self.0.is_empty() {
            return Ok(());
        }
        Err(check_template(self.0))
    }
}

impl NewTemplate {
    pub(super) fn check(&self) -> Result<(), Problem> {
        let mut wrong = Wrong::default();
        wrong.printable("name", Some(&self.name));
        wrong.lines("description", self.description.as_deref());
        wrong.printable("goal", self.goal.as_deref());
        if let Some(language) = &self.language {
            let read = Language::parse(language.as_str());
            if let Err(problem) = read {
                wrong.add("language", problem.to_string());
            }
        }
        wrong.finish()
    }
}

impl TemplateChanges {
    /// What changes. `languages` are those the template has a text in.
    pub(super) fn checked(
        self,
        mut languages: impl Iterator<Item = String>,
    ) -> Result<Changes, Problem> {
        let mut wrong = Wrong::default();
        wrong.printable("name", self.name.as_deref());
        wrong.lines("description", self.description.as_deref());
        wrong.printable("goal", self.goal.as_ref().and_then(Option::as_deref));
        if let Some(language) = &self.language
            && !languages.any(|one| one == *language)
        {
            wrong.add("language", "must be a language this template has a text in");
        }
        wrong.finish()?;
        Ok(Changes {
            name: self.name,
            description: self.description,
            goal: self.goal,
            language: self.language,
        })
    }
}

impl CopyName {
    pub(super) fn check(&self) -> Result<(), Problem> {
        let mut wrong = Wrong::default();
        wrong.printable("name", self.name.as_deref());
        wrong.finish()
    }
}

/// The ids without repeats, in the order they were given. The rules of the body hold their number.
pub(super) fn each_once(ids: Vec<Uuid>) -> Vec<Uuid> {
    let mut once: Vec<Uuid> = Vec::with_capacity(ids.len());
    for id in ids {
        if !once.contains(&id) {
            once.push(id);
        }
    }
    once
}

/// A member that may be left out, given, or given as null.
#[expect(
    clippy::option_option,
    reason = "a member left out stays as it is, and null clears it"
)]
fn present<'de, D: Deserializer<'de>, T: Deserialize<'de>>(
    read: D,
) -> Result<Option<Option<T>>, D::Error> {
    Option::<T>::deserialize(read).map(Some)
}
