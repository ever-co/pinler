// SPDX-License-Identifier: Apache-2.0
//! The closed lists of values the tables keep, each as its text in the database.

use sea_orm::entity::prelude::*;

/// How the answers of a project are judged.
#[derive(Debug, Clone, Copy, PartialEq, Eq, EnumIter, DeriveActiveEnum)]
#[sea_orm(rs_type = "String", db_type = "Text")]
pub(crate) enum JudgeMode {
    /// By a model, with tone and recommendations.
    #[sea_orm(string_value = "model")]
    Model,
    /// By the names alone.
    #[sea_orm(string_value = "names")]
    Names,
}

/// Whose a company is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, EnumIter, DeriveActiveEnum)]
#[sea_orm(rs_type = "String", db_type = "Text")]
pub(crate) enum CompanyKind {
    /// The brand of the project.
    #[sea_orm(string_value = "brand")]
    Brand,
    /// A competitor of it.
    #[sea_orm(string_value = "competitor")]
    Competitor,
}

/// What a domain of a company is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, EnumIter, DeriveActiveEnum)]
#[sea_orm(rs_type = "String", db_type = "Text")]
pub(crate) enum DomainKind {
    /// Its own site.
    #[sea_orm(string_value = "site")]
    Site,
    /// An account of it on a social network.
    #[sea_orm(string_value = "social")]
    Social,
}

/// What the owner of a project is told of its figures.
#[derive(Debug, Clone, Copy, PartialEq, Eq, EnumIter, DeriveActiveEnum)]
#[sea_orm(rs_type = "String", db_type = "Text")]
pub(crate) enum NoticeKind {
    /// The answers name the brand less than the week before.
    #[sea_orm(string_value = "drop")]
    Drop,
    /// The answers of a prompt lead to competitors only.
    #[sea_orm(string_value = "gap")]
    Gap,
    /// The summary of a week.
    #[sea_orm(string_value = "week")]
    Week,
}

/// What a person changed on a day so that the stored answers were read again.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, EnumIter, DeriveActiveEnum)]
#[sea_orm(rs_type = "String", db_type = "Text")]
pub(crate) enum SettingKind {
    /// The companies, or names of them.
    #[sea_orm(string_value = "names")]
    Names,
    /// Whose a domain is, and no name.
    #[sea_orm(string_value = "domains")]
    Domains,
    /// Who judges what an answer says.
    #[sea_orm(string_value = "judge")]
    Judge,
}

/// Who set a value that the module can also work out by itself.
#[derive(Debug, Clone, Copy, PartialEq, Eq, EnumIter, DeriveActiveEnum)]
#[sea_orm(rs_type = "String", db_type = "Text")]
pub(crate) enum SetBy {
    /// A person; the module no longer changes it.
    #[sea_orm(string_value = "person")]
    Person,
    /// The module.
    #[sea_orm(string_value = "worked_out")]
    WorkedOut,
}

/// Where a prompt came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, EnumIter, DeriveActiveEnum)]
#[sea_orm(rs_type = "String", db_type = "Text")]
pub(crate) enum PromptSource {
    /// Written by a person.
    #[sea_orm(string_value = "person")]
    Person,
    /// Drafted while the brand was set up.
    #[sea_orm(string_value = "setup")]
    Setup,
    /// Suggested later and taken.
    #[sea_orm(string_value = "suggested")]
    Suggested,
    /// Translated from another prompt.
    #[sea_orm(string_value = "translated")]
    Translated,
    /// Read from answers asked before.
    #[sea_orm(string_value = "imported")]
    Imported,
}

/// The kind of an engine, as its plugin names it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, EnumIter, DeriveActiveEnum)]
#[sea_orm(rs_type = "String", db_type = "Text")]
pub(crate) enum EngineKind {
    /// A consumer app, read through a supplier.
    #[sea_orm(string_value = "app")]
    App,
    /// A model without search.
    #[sea_orm(string_value = "model")]
    Model,
    /// A model with its own search.
    #[sea_orm(string_value = "model_search")]
    ModelSearch,
}

/// Where a planned sample stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq, EnumIter, DeriveActiveEnum)]
#[sea_orm(rs_type = "String", db_type = "Text")]
pub(crate) enum SlotState {
    /// Waiting for its time.
    #[sea_orm(string_value = "planned")]
    Planned,
    /// Being asked.
    #[sea_orm(string_value = "running")]
    Running,
    /// An answer came back.
    #[sea_orm(string_value = "answered")]
    Answered,
    /// The engine declined to answer.
    #[sea_orm(string_value = "refused")]
    Refused,
    /// The engine answered with nothing.
    #[sea_orm(string_value = "empty")]
    Empty,
    /// Every attempt failed.
    #[sea_orm(string_value = "failed")]
    Failed,
    /// It was not asked, for its reason.
    #[sea_orm(string_value = "skipped")]
    Skipped,
    /// Its time passed before it started.
    #[sea_orm(string_value = "late")]
    Late,
}

/// Why a sample was not asked.
#[derive(Debug, Clone, Copy, PartialEq, Eq, EnumIter, DeriveActiveEnum)]
#[sea_orm(rs_type = "String", db_type = "Text")]
pub(crate) enum SkipReason {
    /// A ceiling of money or attempts was reached.
    #[sea_orm(string_value = "ceiling")]
    Ceiling,
    /// The project is paused.
    #[sea_orm(string_value = "paused")]
    Paused,
    /// The engine is switched off for the project.
    #[sea_orm(string_value = "engine_off")]
    EngineOff,
    /// The connection of the engine has no key.
    #[sea_orm(string_value = "no_key")]
    NoKey,
    /// The route failed too often and rests.
    #[sea_orm(string_value = "route_paused")]
    RoutePaused,
    /// The workspace switched the module off.
    #[sea_orm(string_value = "module_off")]
    ModuleOff,
}

/// How a question is sent.
#[derive(Debug, Clone, Copy, PartialEq, Eq, EnumIter, DeriveActiveEnum)]
#[sea_orm(rs_type = "String", db_type = "Text")]
pub(crate) enum Mode {
    /// At once.
    #[sea_orm(string_value = "fast")]
    Fast,
    /// Through the slower, cheaper queue of the engine.
    #[sea_orm(string_value = "slow")]
    Slow,
}

/// How the text of an answer is written.
#[derive(Debug, Clone, Copy, PartialEq, Eq, EnumIter, DeriveActiveEnum)]
#[sea_orm(rs_type = "String", db_type = "Text")]
pub(crate) enum AnswerFormat {
    /// Plain text.
    #[sea_orm(string_value = "plain")]
    Plain,
    /// Markdown.
    #[sea_orm(string_value = "markdown")]
    Markdown,
    /// HTML.
    #[sea_orm(string_value = "html")]
    Html,
}

/// Whether the searches behind an answer are known.
#[derive(Debug, Clone, Copy, PartialEq, Eq, EnumIter, DeriveActiveEnum)]
#[sea_orm(rs_type = "String", db_type = "Text")]
pub(crate) enum SearchesState {
    /// The engine shows them.
    #[sea_orm(string_value = "shown")]
    Shown,
    /// The engine searched and does not show what.
    #[sea_orm(string_value = "hidden")]
    Hidden,
    /// The engine does not search.
    #[sea_orm(string_value = "not_offered")]
    NotOffered,
}

impl From<ever_pinler_answer_engine_api::EngineKind> for EngineKind {
    fn from(kind: ever_pinler_answer_engine_api::EngineKind) -> Self {
        use ever_pinler_answer_engine_api::EngineKind as Named;
        match kind {
            Named::App => Self::App,
            Named::Model => Self::Model,
            Named::ModelSearch => Self::ModelSearch,
        }
    }
}

impl From<EngineKind> for ever_pinler_answer_engine_api::EngineKind {
    fn from(kind: EngineKind) -> Self {
        match kind {
            EngineKind::App => Self::App,
            EngineKind::Model => Self::Model,
            EngineKind::ModelSearch => Self::ModelSearch,
        }
    }
}

impl From<AnswerFormat> for ever_pinler_answer_engine_api::AnswerFormat {
    fn from(format: AnswerFormat) -> Self {
        match format {
            AnswerFormat::Plain => Self::Plain,
            AnswerFormat::Markdown => Self::Markdown,
            AnswerFormat::Html => Self::Html,
        }
    }
}

impl From<SearchesState> for ever_pinler_answer_engine_api::SearchesOffer {
    fn from(state: SearchesState) -> Self {
        match state {
            SearchesState::Shown => Self::Shown,
            SearchesState::Hidden => Self::Hidden,
            SearchesState::NotOffered => Self::NotOffered,
        }
    }
}

/// How an answer came in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, EnumIter, DeriveActiveEnum)]
#[sea_orm(rs_type = "String", db_type = "Text")]
pub(crate) enum AnswerSource {
    /// Asked by this module.
    #[sea_orm(string_value = "sampled")]
    Sampled,
    /// Read from answers asked before.
    #[sea_orm(string_value = "imported")]
    Imported,
}

/// What an engine put inside an answer besides its text.
#[derive(Debug, Clone, Copy, PartialEq, Eq, EnumIter, DeriveActiveEnum)]
#[sea_orm(rs_type = "String", db_type = "Text")]
pub(crate) enum ExtraKind {
    /// A sponsored block.
    #[sea_orm(string_value = "sponsored")]
    Sponsored,
    /// A product card.
    #[sea_orm(string_value = "product")]
    Product,
}

/// Where the reading of a cited page stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq, EnumIter, DeriveActiveEnum)]
#[sea_orm(rs_type = "String", db_type = "Text")]
pub(crate) enum ReadState {
    /// Not read yet.
    #[sea_orm(string_value = "waiting")]
    Waiting,
    /// Read.
    #[sea_orm(string_value = "read")]
    Read,
    /// The page is gone.
    #[sea_orm(string_value = "gone")]
    Gone,
    /// The page could not be read.
    #[sea_orm(string_value = "failed")]
    Failed,
}

/// What an answer does with a company.
#[derive(Debug, Clone, Copy, PartialEq, Eq, EnumIter, DeriveActiveEnum)]
#[sea_orm(rs_type = "String", db_type = "Text")]
pub(crate) enum MentionState {
    /// A real mention.
    #[sea_orm(string_value = "named")]
    Named,
    /// The name stands for something else.
    #[sea_orm(string_value = "other_meaning")]
    OtherMeaning,
    /// The name stands for another company.
    #[sea_orm(string_value = "other_company")]
    OtherCompany,
    /// The engine says it does not know the company.
    #[sea_orm(string_value = "knows_nothing")]
    KnowsNothing,
    /// No passage could be about it.
    #[sea_orm(string_value = "not_named")]
    NotNamed,
    /// A passage could be about it, and no judge has ruled yet.
    #[sea_orm(string_value = "unjudged")]
    Unjudged,
}

/// How an answer speaks of a company it names.
#[derive(Debug, Clone, Copy, PartialEq, Eq, EnumIter, DeriveActiveEnum)]
#[sea_orm(rs_type = "String", db_type = "Text")]
pub(crate) enum Tone {
    /// Well.
    #[sea_orm(string_value = "positive")]
    Positive,
    /// Plainly.
    #[sea_orm(string_value = "neutral")]
    Neutral,
    /// With praise and doubt.
    #[sea_orm(string_value = "mixed")]
    Mixed,
    /// Badly.
    #[sea_orm(string_value = "negative")]
    Negative,
}

/// What a passage does with a fact about the brand.
#[derive(Debug, Clone, Copy, PartialEq, Eq, EnumIter, DeriveActiveEnum)]
#[sea_orm(rs_type = "String", db_type = "Text")]
pub(crate) enum ClaimVerdict {
    /// It says the same.
    #[sea_orm(string_value = "agrees")]
    Agrees,
    /// It says otherwise.
    #[sea_orm(string_value = "contradicts")]
    Contradicts,
    /// No fact settles it.
    #[sea_orm(string_value = "unclear")]
    Unclear,
}

/// Where an item of an opportunity digest stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq, EnumIter, DeriveActiveEnum)]
#[sea_orm(rs_type = "String", db_type = "Text")]
pub(crate) enum ItemState {
    /// Nobody acted on it yet.
    #[sea_orm(string_value = "open")]
    Open,
    /// It became an action.
    #[sea_orm(string_value = "taken")]
    Taken,
    /// Somebody put it aside.
    #[sea_orm(string_value = "dismissed")]
    Dismissed,
    /// It is done.
    #[sea_orm(string_value = "done")]
    Done,
}

/// Where a share of voice report stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq, EnumIter, DeriveActiveEnum)]
#[sea_orm(rs_type = "String", db_type = "Text")]
pub(crate) enum ReportState {
    /// Waiting for its turn.
    #[sea_orm(string_value = "queued")]
    Queued,
    /// Being made, phase by phase.
    #[sea_orm(string_value = "running")]
    Running,
    /// Ready.
    #[sea_orm(string_value = "done")]
    Done,
    /// It could not be made.
    #[sea_orm(string_value = "failed")]
    Failed,
}

/// What a model call of this module was for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, EnumIter, DeriveActiveEnum)]
#[sea_orm(rs_type = "String", db_type = "Text")]
pub(crate) enum CallKind {
    /// The research that drafts the set-up of a brand.
    #[sea_orm(string_value = "setup")]
    Setup,
    /// Prompts suggested to a person.
    #[sea_orm(string_value = "suggest")]
    Suggest,
    /// Prompts written in another language.
    #[sea_orm(string_value = "translate")]
    Translate,
    /// The weekly list of what to do.
    #[sea_orm(string_value = "opportunities")]
    Opportunities,
    /// Reading an answer for the companies it names.
    #[sea_orm(string_value = "judge")]
    Judge,
    /// The intent and topic of a prompt.
    #[sea_orm(string_value = "label")]
    Label,
}

/// How a model call ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq, EnumIter, DeriveActiveEnum)]
#[sea_orm(rs_type = "String", db_type = "Text")]
pub(crate) enum CallOutcome {
    /// It was sent and no answer is back yet. It counts against the cap.
    #[sea_orm(string_value = "started")]
    Started,
    /// The model answered.
    #[sea_orm(string_value = "answered")]
    Answered,
    /// The model or its service would not answer.
    #[sea_orm(string_value = "refused")]
    Refused,
    /// The call broke.
    #[sea_orm(string_value = "failed")]
    Failed,
}

/// Where a run of set-up research stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq, EnumIter, DeriveActiveEnum)]
#[sea_orm(rs_type = "String", db_type = "Text")]
pub(crate) enum SetupState {
    /// Waiting for its turn.
    #[sea_orm(string_value = "queued")]
    Queued,
    /// The model is asked.
    #[sea_orm(string_value = "running")]
    Running,
    /// The draft is there.
    #[sea_orm(string_value = "done")]
    Done,
    /// The model would not answer; its message is kept.
    #[sea_orm(string_value = "refused")]
    Refused,
    /// It broke; a sentence says why.
    #[sea_orm(string_value = "failed")]
    Failed,
}
