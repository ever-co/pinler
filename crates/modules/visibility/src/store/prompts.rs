// SPDX-License-Identifier: Apache-2.0
//! The prompts of a project and their tags.

use std::collections::{BTreeMap, BTreeSet};

use ever_pinler_db::{DbErr, TenantTxn};
use sea_orm::ActiveValue::Set;
use sea_orm::entity::prelude::*;
use sea_orm::{Condition, QueryOrder, QuerySelect};
use time::OffsetDateTime;

use crate::domain::labels::{Intent, Stage};
use crate::domain::prompts::names_brand;
use crate::store::companies::companies_of;
use crate::store::engines::Writer;
use crate::tables::kinds::{CompanyKind, PromptSource, SetBy};
use crate::tables::setup::{persona, prompt, prompt_tag};

/// A prompt as a person adds it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct NewPrompt {
    pub(crate) text: String,
    pub(crate) key: String,
    pub(crate) country: String,
    pub(crate) language: String,
    /// `WorkedOut` when the language was found from the words, `Person` when a person chose it.
    pub(crate) language_set_by: SetBy,
    pub(crate) persona: Option<Uuid>,
    pub(crate) tags: Vec<String>,
    /// Worked out from the brand's names.
    pub(crate) branded: bool,
    /// The prompt this one is a variant of.
    pub(crate) parent: Option<Uuid>,
    pub(crate) source: PromptSource,
}

/// What becomes of the persona of a prompt.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) enum PersonaChange {
    /// It stays.
    #[default]
    Keep,
    /// The prompt has none.
    Clear,
    /// The prompt is asked for this one.
    Set(Uuid),
}

/// What becomes of whether a prompt names the brand.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) enum BrandedChange {
    /// It stays, and so does who set it.
    #[default]
    Keep,
    /// A person says so; the module no longer changes it.
    ByHand(bool),
    /// Worked out from the brand's names, now and whenever they change.
    WorkedOut(bool),
}

/// What becomes of the intent or the stage of a prompt.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) enum LabelChange {
    /// It stays while the text does; a new text is labelled again unless a person set it.
    #[default]
    Keep,
    /// A person sets it; the model no longer changes it.
    ByHand(&'static str),
    /// The model labels it again.
    Again,
}

/// What becomes of the language of a prompt.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) enum LanguageChange {
    /// It stays, and so does who set it.
    #[default]
    Keep,
    /// A person chose it; a new text no longer changes it.
    ByHand(String),
    /// Found from the words, now and after every new text.
    WorkedOut(String),
}

/// What becomes of the group of a prompt.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) enum ParentChange {
    /// It stays where it is.
    #[default]
    Keep,
    /// It is a prompt of its own.
    Clear,
    /// It is a variant of this prompt.
    Set(Uuid),
}

/// What a person changes of a prompt; what is `None` stays.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct PromptChange {
    pub(crate) text: Option<(String, String)>,
    pub(crate) enabled: Option<bool>,
    pub(crate) persona: PersonaChange,
    pub(crate) tags: Option<Vec<String>>,
    pub(crate) branded: BrandedChange,
    pub(crate) intent: LabelChange,
    pub(crate) stage: LabelChange,
    pub(crate) language: LanguageChange,
    pub(crate) parent: ParentChange,
}

/// A label and who set it after a change, or `None` when both stay.
fn label_after(
    change: LabelChange,
    set_by: Option<SetBy>,
    new_text: bool,
) -> Option<(Option<String>, Option<SetBy>)> {
    match change {
        LabelChange::ByHand(key) => Some((Some(key.to_owned()), Some(SetBy::Person))),
        LabelChange::Again => Some((None, None)),
        LabelChange::Keep if new_text && set_by != Some(SetBy::Person) => Some((None, None)),
        LabelChange::Keep => None,
    }
}

impl Writer<'_> {
    fn workspace_id(&self) -> Uuid {
        self.txn.scope().workspace().uuid()
    }

    /// Adds prompts that are on, written by a person, in the order given.
    pub(crate) async fn add_prompts(&self, prompts: Vec<NewPrompt>) -> Result<Vec<Uuid>, DbErr> {
        let conn = self.txn.conn();
        let mut added = Vec::with_capacity(prompts.len());
        for one in prompts {
            let id = self.ids.next();
            let row = prompt::ActiveModel {
                id: Set(id),
                workspace_id: Set(self.workspace_id()),
                project_id: Set(self.project),
                parent_id: Set(one.parent),
                text: Set(one.text),
                text_key: Set(one.key),
                language: Set(one.language),
                language_set_by: Set(one.language_set_by),
                country: Set(one.country),
                persona_id: Set(one.persona),
                intent: Set(None),
                intent_set_by: Set(None),
                stage: Set(None),
                stage_set_by: Set(None),
                branded: Set(one.branded),
                branded_set_by: Set(SetBy::WorkedOut),
                enabled: Set(true),
                source: Set(one.source),
                pool_position: Set(None),
                created_at: Set(self.now),
                updated_at: Set(self.now),
            };
            row.insert(conn).await?;
            self.put_tags(id, &one.tags).await?;
            added.push(id);
        }
        Ok(added)
    }

    /// Changes a prompt of the project. `None` when the project has no such prompt.
    pub(crate) async fn change_prompt(
        &self,
        id: Uuid,
        change: PromptChange,
    ) -> Result<Option<prompt::Model>, DbErr> {
        let Some(found) = prompt_of(self.txn, self.project, id).await? else {
            return Ok(None);
        };
        let new_text = change
            .text
            .as_ref()
            .is_some_and(|(_, key)| *key != found.text_key);
        let intent = label_after(change.intent, found.intent_set_by, new_text);
        let stage = label_after(change.stage, found.stage_set_by, new_text);
        let mut row = prompt::ActiveModel::from(found);
        if let Some((value, set_by)) = intent {
            row.intent = Set(value);
            row.intent_set_by = Set(set_by);
        }
        if let Some((value, set_by)) = stage {
            row.stage = Set(value);
            row.stage_set_by = Set(set_by);
        }
        if let Some((text, key)) = change.text {
            row.text = Set(text);
            row.text_key = Set(key);
        }
        if let Some(enabled) = change.enabled {
            row.enabled = Set(enabled);
        }
        match change.language {
            LanguageChange::Keep => {}
            LanguageChange::ByHand(language) => {
                row.language = Set(language);
                row.language_set_by = Set(SetBy::Person);
            }
            LanguageChange::WorkedOut(language) => {
                row.language = Set(language);
                row.language_set_by = Set(SetBy::WorkedOut);
            }
        }
        match change.parent {
            ParentChange::Keep => {}
            ParentChange::Clear => row.parent_id = Set(None),
            ParentChange::Set(parent) => row.parent_id = Set(Some(parent)),
        }
        match change.persona {
            PersonaChange::Keep => {}
            PersonaChange::Clear => row.persona_id = Set(None),
            PersonaChange::Set(persona) => row.persona_id = Set(Some(persona)),
        }
        match change.branded {
            BrandedChange::Keep => {}
            BrandedChange::ByHand(branded) => {
                row.branded = Set(branded);
                row.branded_set_by = Set(SetBy::Person);
            }
            BrandedChange::WorkedOut(branded) => {
                row.branded = Set(branded);
                row.branded_set_by = Set(SetBy::WorkedOut);
            }
        }
        row.updated_at = Set(self.now);
        let changed = row.update(self.txn.conn()).await?;
        if let Some(tags) = change.tags {
            self.put_tags(id, &tags).await?;
        }
        Ok(Some(changed))
    }

    /// Puts these tags in place of the ones the prompt had.
    async fn put_tags(&self, prompt_id: Uuid, tags: &[String]) -> Result<(), DbErr> {
        let conn = self.txn.conn();
        prompt_tag::Entity::delete_many()
            .filter(prompt_tag::Column::PromptId.eq(prompt_id))
            .exec(conn)
            .await?;
        for tag in tags {
            let row = prompt_tag::ActiveModel {
                id: Set(self.ids.next()),
                workspace_id: Set(self.workspace_id()),
                project_id: Set(self.project),
                prompt_id: Set(prompt_id),
                tag: Set(tag.clone()),
                created_at: Set(self.now),
                updated_at: Set(self.now),
            };
            row.insert(conn).await?;
        }
        Ok(())
    }
}

/// The prompts of a project, the oldest first.
pub(crate) async fn prompts_of(
    txn: &TenantTxn,
    project: Uuid,
) -> Result<Vec<prompt::Model>, DbErr> {
    prompt::Entity::find()
        .filter(prompt::Column::ProjectId.eq(project))
        .order_by_asc(prompt::Column::CreatedAt)
        .order_by_asc(prompt::Column::Id)
        .all(txn.conn())
        .await
}

/// One prompt of a project.
pub(crate) async fn prompt_of(
    txn: &TenantTxn,
    project: Uuid,
    id: Uuid,
) -> Result<Option<prompt::Model>, DbErr> {
    prompt::Entity::find_by_id(id)
        .filter(prompt::Column::ProjectId.eq(project))
        .one(txn.conn())
        .await
}

/// The tags of every prompt of a project, by prompt, each list in order of the alphabet.
pub(crate) async fn tags_of(
    txn: &TenantTxn,
    project: Uuid,
) -> Result<BTreeMap<Uuid, Vec<String>>, DbErr> {
    let rows = prompt_tag::Entity::find()
        .filter(prompt_tag::Column::ProjectId.eq(project))
        .order_by_asc(prompt_tag::Column::Tag)
        .all(txn.conn())
        .await?;
    let mut tags: BTreeMap<Uuid, Vec<String>> = BTreeMap::new();
    for row in rows {
        tags.entry(row.prompt_id).or_default().push(row.tag);
    }
    Ok(tags)
}

/// The texts of these prompts.
pub(crate) async fn texts_of(
    txn: &TenantTxn,
    ids: impl IntoIterator<Item = Uuid>,
) -> Result<BTreeMap<Uuid, String>, DbErr> {
    let texts: Vec<(Uuid, String)> = prompt::Entity::find()
        .select_only()
        .column(prompt::Column::Id)
        .column(prompt::Column::Text)
        .filter(prompt::Column::Id.is_in(ids))
        .into_tuple()
        .all(txn.conn())
        .await?;
    Ok(texts.into_iter().collect())
}

/// The prompts of a project that name its brand.
pub(crate) async fn branded_of(txn: &TenantTxn, project: Uuid) -> Result<BTreeSet<Uuid>, DbErr> {
    let branded: Vec<Uuid> = prompt::Entity::find()
        .select_only()
        .column(prompt::Column::Id)
        .filter(prompt::Column::ProjectId.eq(project))
        .filter(prompt::Column::Branded.eq(true))
        .into_tuple()
        .all(txn.conn())
        .await?;
    Ok(branded.into_iter().collect())
}

/// Whether a persona belongs to the project.
pub(crate) async fn has_persona(txn: &TenantTxn, project: Uuid, id: Uuid) -> Result<bool, DbErr> {
    let found = persona::Entity::find_by_id(id)
        .filter(persona::Column::ProjectId.eq(project))
        .count(txn.conn())
        .await?;
    Ok(found > 0)
}

/// The names of the brand of a project: its name and other names; none before the brand is set.
pub(crate) async fn brand_names(txn: &TenantTxn, project: Uuid) -> Result<Vec<String>, DbErr> {
    let brands = companies_of(txn, project, CompanyKind::Brand).await?;
    Ok(brands.into_iter().flat_map(|brand| brand.names).collect())
}

/// Works out again whether each prompt names the brand, after its names changed. Prompts a person set stay as they are.
/// Answers how many changed.
pub(crate) async fn work_out_branded(
    txn: &TenantTxn,
    project: Uuid,
    now: OffsetDateTime,
) -> Result<usize, DbErr> {
    let names = brand_names(txn, project).await?;
    let worked_out = prompt::Entity::find()
        .filter(prompt::Column::ProjectId.eq(project))
        .filter(prompt::Column::BrandedSetBy.eq(SetBy::WorkedOut))
        .all(txn.conn())
        .await?;
    let mut changed = 0;
    for found in worked_out {
        let branded = names_brand(&found.text, &names);
        if branded == found.branded {
            continue;
        }
        let mut row = prompt::ActiveModel::from(found);
        row.branded = Set(branded);
        row.updated_at = Set(now);
        row.update(txn.conn()).await?;
        changed += 1;
    }
    Ok(changed)
}

/// The prompts of a project that wait for the model to label their intent or their stage, the oldest first.
pub(crate) async fn waiting_labels(
    txn: &TenantTxn,
    project: Uuid,
    most: usize,
) -> Result<Vec<prompt::Model>, DbErr> {
    let waits = Condition::any()
        .add(prompt::Column::IntentSetBy.is_null())
        .add(prompt::Column::StageSetBy.is_null());
    prompt::Entity::find()
        .filter(prompt::Column::ProjectId.eq(project))
        .filter(waits)
        .order_by_asc(prompt::Column::CreatedAt)
        .order_by_asc(prompt::Column::Id)
        .limit(u64::try_from(most).unwrap_or(u64::MAX))
        .all(txn.conn())
        .await
}

/// The labels the model gave a prompt, as its text was when it was asked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ModelLabels {
    pub(crate) prompt: Uuid,
    pub(crate) key: String,
    pub(crate) intent: Intent,
    pub(crate) stage: Stage,
}

/// Writes the labels of the model where they still wait: a prompt whose text changed since, or a label a person set in
/// the meantime, stays as it is.
pub(crate) async fn write_labels(
    txn: &TenantTxn,
    project: Uuid,
    labels: &[ModelLabels],
    now: OffsetDateTime,
) -> Result<(), DbErr> {
    for one in labels {
        let of_prompt = || {
            prompt::Entity::update_many()
                .col_expr(prompt::Column::UpdatedAt, Expr::value(now))
                .filter(prompt::Column::Id.eq(one.prompt))
                .filter(prompt::Column::ProjectId.eq(project))
                .filter(prompt::Column::TextKey.eq(one.key.as_str()))
        };
        of_prompt()
            .col_expr(prompt::Column::Intent, Expr::value(one.intent.key()))
            .col_expr(prompt::Column::IntentSetBy, Expr::value(SetBy::WorkedOut))
            .filter(prompt::Column::IntentSetBy.is_null())
            .exec(txn.conn())
            .await?;
        of_prompt()
            .col_expr(prompt::Column::Stage, Expr::value(one.stage.key()))
            .col_expr(prompt::Column::StageSetBy, Expr::value(SetBy::WorkedOut))
            .filter(prompt::Column::StageSetBy.is_null())
            .exec(txn.conn())
            .await?;
    }
    Ok(())
}
