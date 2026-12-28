// SPDX-License-Identifier: Apache-2.0
//! What the operations answer.

use std::collections::HashMap;

use ever_pinler_core::record::RecordRef;
use ever_pinler_module_api::CardAnswer;
use serde::{Deserialize, Serialize};
use time::OffsetDateTime;
use utoipa::ToSchema;
use uuid::Uuid;

use super::who::{ChangerView, Names};
use crate::items::{Goals, InLanguage, Line};
use crate::tables::item;
use crate::tables::kinds::StoredKind;

/// What a template is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "kebab-case")]
#[schema(as = TemplateKind)]
pub(super) enum KindView {
    /// Asks somebody to confirm that they signed up.
    Confirmation,
    /// Greets somebody who joined.
    Welcome,
    /// One e-mail to many.
    EMail,
    /// One step of a series.
    Step,
    /// A letter to one person who did not join anything.
    Letter,
}

impl From<StoredKind> for KindView {
    fn from(kind: StoredKind) -> Self {
        match kind {
            StoredKind::Confirmation => Self::Confirmation,
            StoredKind::Welcome => Self::Welcome,
            StoredKind::EMail => Self::EMail,
            StoredKind::Step => Self::Step,
            StoredKind::Letter => Self::Letter,
        }
    }
}

impl From<KindView> for StoredKind {
    fn from(kind: KindView) -> Self {
        match kind {
            KindView::Confirmation => Self::Confirmation,
            KindView::Welcome => Self::Welcome,
            KindView::EMail => Self::EMail,
            KindView::Step => Self::Step,
            KindView::Letter => Self::Letter,
        }
    }
}

/// Where a text stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "kebab-case")]
#[schema(as = TemplateTextState)]
pub(super) enum StateView {
    /// Nobody approved a version of it.
    Draft,
    /// A person approved a version of it, and somebody took that back since. Nothing is sent with it.
    NotInUse,
    /// The draft says what the approved version says.
    Approved,
    /// The approved version is in use, and a newer draft waits.
    ApprovedWithNewerDraft,
}

/// The version of a text that is in use.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
#[schema(as = TemplateVersionInUse)]
pub(super) struct InUse {
    id: Uuid,
    /// Its number in its language.
    number: i32,
}

/// The text of a template in one language, without its words.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
#[schema(as = TemplateLanguage)]
pub(super) struct LanguageView {
    language: String,
    state: StateView,
    #[schema(required = true)]
    approved_version: Option<InUse>,
    /// Counts the saves of the draft.
    revision: i32,
    changed_by: ChangerView,
    #[serde(with = "ever_pinler_core::moment")]
    changed_at: OffsetDateTime,
}

/// The record of another part a text belongs to.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
#[schema(as = TemplateOwner)]
pub(super) struct OwnerView {
    /// Null while that part is off or the record is gone.
    #[schema(required = true)]
    title: Option<String>,
    /// The page where the text is changed.
    #[schema(required = true)]
    address: Option<String>,
}

/// A template, without the words of its texts.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
#[schema(as = Template)]
pub(super) struct TemplateView {
    id: Uuid,
    project_id: Uuid,
    kind: KindView,
    /// Empty for a text that belongs to a record of another part.
    #[schema(max_length = 120)]
    name: String,
    #[schema(max_length = 500)]
    description: String,
    #[schema(required = true)]
    goal: Option<String>,
    /// The language that is taken where nobody asked for one that is there.
    language: String,
    /// Its text in each language it has.
    languages: Vec<LanguageView>,
    /// The record of another part it belongs to. Null for a template of the project.
    #[schema(required = true)]
    belongs_to: Option<OwnerView>,
    /// Counts the changes of its name, description, goal and language.
    revision: i32,
    #[serde(with = "ever_pinler_core::moment::option")]
    #[schema(required = true)]
    archived_at: Option<OffsetDateTime>,
    #[serde(with = "ever_pinler_core::moment")]
    created_at: OffsetDateTime,
    changed_by: ChangerView,
    /// The last change of it or of one of its texts.
    #[serde(with = "ever_pinler_core::moment")]
    changed_at: OffsetDateTime,
}

/// How many templates have a goal.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
#[schema(as = TemplateGoal)]
pub(super) struct GoalView {
    /// Null: those without one.
    #[schema(required = true)]
    goal: Option<String>,
    templates: u64,
}

/// A part of the list of templates.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
#[schema(as = TemplateList)]
pub(super) struct ListAnswer {
    pub(super) templates: Vec<TemplateView>,
    /// How many there are in all with this filter.
    pub(super) total: u64,
    /// How many there are of each goal, whatever goal was asked for.
    pub(super) goals: Vec<GoalView>,
}

/// Some templates.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
#[schema(as = Templates)]
pub(super) struct TemplatesView {
    pub(super) templates: Vec<TemplateView>,
}

/// The templates that somebody archived or brought back.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
#[schema(as = MovedTemplates)]
pub(super) struct MovedView {
    /// Those that this call changed. One that was there already is not among them.
    pub(super) changed: Vec<Uuid>,
    /// Every one that was chosen, as it is now.
    pub(super) templates: Vec<TemplateView>,
}

/// The records of other parts some texts belong to, as those parts show them.
pub(super) type Owners = HashMap<Uuid, CardAnswer>;

/// The record of another part a template belongs to.
pub(super) fn owner_of(item: &item::Model) -> Option<RecordRef> {
    let (kind, id) = (item.owner_kind.as_deref()?, item.owner_id?);
    RecordRef::read(&format!("{kind}:{id}"))
}

impl TemplateView {
    pub(super) fn of(line: Line, names: &Names, owners: &Owners) -> Self {
        let Line { item, texts } = line;
        let belongs_to = item.owner_id.map(|owner| OwnerView::of(owners.get(&owner)));
        Self {
            id: item.id,
            project_id: item.project_id,
            kind: item.kind.into(),
            name: item.name,
            description: item.description,
            goal: item.goal,
            language: item.language,
            languages: texts
                .into_iter()
                .map(|text| LanguageView::of(text, names))
                .collect(),
            belongs_to,
            revision: item.revision,
            archived_at: item.archived_at,
            created_at: item.created_at,
            changed_by: names.view(&item.changed_by),
            changed_at: item.changed_at,
        }
    }
}

impl LanguageView {
    pub(super) fn of(text: InLanguage, names: &Names) -> Self {
        let state = match (text.approved, text.has_newer_draft) {
            (None, _) if text.was_approved => StateView::NotInUse,
            (None, _) => StateView::Draft,
            (Some(_), false) => StateView::Approved,
            (Some(_), true) => StateView::ApprovedWithNewerDraft,
        };
        Self {
            state,
            approved_version: text.approved.map(|(id, number)| InUse { id, number }),
            revision: text.revision,
            changed_by: names.view(&text.changed_by),
            changed_at: text.changed_at,
            language: text.language,
        }
    }
}

impl OwnerView {
    fn of(record: Option<&CardAnswer>) -> Self {
        let card = match record {
            Some(CardAnswer::Card(card)) => Some(card),
            _ => None,
        };
        Self {
            title: card.map(|card| card.title.clone()),
            address: card.map(|card| card.address.clone()),
        }
    }
}

/// The counts in the order of the goals, those without one first.
pub(super) fn goals_view(goals: Goals) -> Vec<GoalView> {
    let views = goals.into_iter();
    views
        .map(|(goal, templates)| GoalView { goal, templates })
        .collect()
}
