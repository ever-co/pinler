// SPDX-License-Identifier: Apache-2.0
//! A kind of row in the plan of a campaign, and everything the plan asks about it.

use ever_pinler_approvals_api::{Approval, Fingerprint};
use ever_pinler_core::actor::Actor;
use ever_pinler_core::contract::ContractRef;
use ever_pinler_core::declaration::Declaration;
use ever_pinler_core::name::{DeclName, RecordKind};
use ever_pinler_core::record::RecordRef;
use ever_pinler_people_api::SnapshotId;
use ever_pinler_projects_api::ProjectId;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use time::OffsetDateTime;
use uuid::Uuid;

/// How many records one question names at most.
pub const MAX_READ: usize = 50;

/// How many records one answer offers at most.
pub const MAX_OFFERED: usize = 50;

/// The longest word of a kind, in characters.
const WORD_LENGTH: usize = 40;

/// The longest sentence of a kind, in characters.
const SENTENCE_LENGTH: usize = 240;

/// How many rows of one kind a plan holds at most, whatever its module says.
const MOST_ROWS: u8 = 30;

ever_pinler_core::id_type!(
    /// A campaign.
    CampaignId
);
ever_pinler_core::id_type!(
    /// A row of a plan.
    CampaignRowId
);

/// Whose yes lets a row of this kind go out.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum Asks {
    /// The yes of the campaign.
    WithTheCampaign,
    /// Each thing in it asks a person by itself, such as each letter. The yes of the campaign never covers it.
    EachItsOwn,
    /// Nothing goes out by it.
    Nothing,
}

/// What the day of a row means.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum RowDays {
    /// It happens at a moment.
    Moment,
    /// It works from a day until another one.
    FromUntil,
}

/// Whether the plan can make a new record of this kind.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum MakesOne {
    /// With a title alone.
    FromATitle,
    /// Not here. A person makes it in its own part, and the plan takes in what is there.
    No,
}

/// A kind of row a module brings: `campaigns.part@1`. The module says so with `.declares::<CampaignPart>()` in its manifest
/// and `registrar.declares(kind, answers)`.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
pub struct CampaignPart {
    /// Its name, which begins with the id of the module, such as `content.article`.
    pub name: DeclName,
    /// The kind of record behind a row.
    #[schemars(with = "String")]
    pub record: RecordKind,
    /// What a person reads, such as "Article".
    pub word: String,
    /// What it does and what its day means, in a sentence or two.
    pub sentence: String,
    /// Its place among the kinds that can be added, the lowest first.
    pub order: u16,
    /// Whose yes lets it go out.
    pub asks: Asks,
    /// What its day means.
    pub days: RowDays,
    /// How many rows of this kind one plan holds.
    pub most: u8,
    /// Whether it writes to the people of the campaign, so that the campaign needs some.
    pub needs_people: bool,
    /// Whether the plan can make a new one.
    pub makes: MakesOne,
}

impl Declaration for CampaignPart {
    const DECLARATION: ContractRef = ContractRef::from_static("campaigns.part", 1);
    type Asked = PartAsked;
    type Answer = PartSaid;

    fn name(&self) -> &DeclName {
        &self.name
    }

    fn problems(&self) -> Vec<String> {
        let mut problems = Vec::new();
        for (what, text, most) in [
            ("its word", &self.word, WORD_LENGTH),
            ("its sentence", &self.sentence, SENTENCE_LENGTH),
        ] {
            if text.trim().is_empty() || text.chars().count() > most {
                problems.push(format!("{what} needs 1 to {most} characters"));
            }
        }
        if !(1..=MOST_ROWS).contains(&self.most) {
            problems.push(format!("a plan holds 1 to {MOST_ROWS} rows of a kind"));
        }
        problems
    }
}

/// What the plan asks a kind of row. Reading is asked outside a transaction. Everything that changes a record is asked
/// inside the transaction of the campaign, so that both are kept or neither.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum PartAsked {
    /// Which records of the project could come in. The answer is [`PartSaid::Offers`].
    Offer(OfferRows),
    /// How these records stand. The answer is [`PartSaid::Rows`].
    Read(ReadRows),
    /// What the page for the yes prints of a record. The answer is [`PartSaid::Shown`].
    Show(ShowRow),
    /// Make a new one. The answer is [`PartSaid::Made`].
    Make(MakeRow),
    /// Make one like this one, as a draft. The answer is [`PartSaid::Made`] or [`PartSaid::Told`] with the reason why not.
    Copy(CopyRow),
    /// Begin, or take over the time when it begins. The same key begins it once. The answer is [`PartSaid::Told`].
    Start(Box<StartRow>),
    /// Hold what did not go out yet. The answer is [`PartSaid::Told`].
    Pause(ChangeRow),
    /// Let it go on. The answer is [`PartSaid::Told`].
    GoOn(ChangeRow),
    /// End it. What somebody has stays with them. The answer is [`PartSaid::Told`].
    Stop(ChangeRow),
}

/// What a kind of row answers.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum PartSaid {
    /// Up to [`MAX_OFFERED`] records that can come in, the ones that changed last first.
    Offers(Vec<Offer>),
    /// The records that are there, in any order. One that is gone is left out.
    Rows(Vec<PartRow>),
    /// What a person reads before the yes.
    Shown(ShownPart),
    /// The id of the new record.
    Made(Uuid),
    /// What came of it.
    Told(Told),
}

/// The question which records of a project could come into a plan.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct OfferRows {
    /// The project.
    pub project: ProjectId,
    /// Words of the title. Left out for all of them.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub words: Option<String>,
}

/// The question how records stand.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ReadRows {
    /// The project.
    pub project: ProjectId,
    /// The records, at most [`MAX_READ`].
    pub records: Vec<Uuid>,
}

/// The question what a person reads of a record before the yes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ShowRow {
    /// The project.
    pub project: ProjectId,
    /// The record.
    pub record: Uuid,
}

/// The wish for a new record.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct MakeRow {
    /// The project.
    pub project: ProjectId,
    /// The campaign it is for.
    pub campaign: CampaignId,
    /// What it is called.
    pub title: String,
    /// Who asks.
    pub actor: Actor,
}

/// The wish for a record like another one.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct CopyRow {
    /// The project of the first one.
    pub project: ProjectId,
    /// The first one.
    pub record: Uuid,
    /// The project of the new one, of the same workspace.
    pub to: ProjectId,
    /// The campaign the new one is for.
    pub campaign: CampaignId,
    /// Who asks.
    pub actor: Actor,
}

/// The wish that a record begins.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct StartRow {
    /// One key is one start.
    pub key: String,
    /// The project.
    pub project: ProjectId,
    /// The campaign it belongs to.
    pub campaign: CampaignId,
    /// The record.
    pub record: Uuid,
    /// The yes. Left out for a kind that asks for each thing by itself, or for nothing: nothing was approved for it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub proof: Option<PlanProof>,
    /// The people of the campaign, fixed with the yes. Left out where it writes to nobody by name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub people: Option<SnapshotId>,
    /// When it begins. Left out: now.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        with = "time::serde::rfc3339::option"
    )]
    #[schemars(with = "Option<String>", extend("format" = "date-time"))]
    pub at: Option<OffsetDateTime>,
    /// When it ends, for a kind that works for some days.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        with = "time::serde::rfc3339::option"
    )]
    #[schemars(with = "Option<String>", extend("format" = "date-time"))]
    pub until: Option<OffsetDateTime>,
    /// Who asks.
    pub actor: Actor,
}

/// The wish to hold a record, to let it go on or to end it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ChangeRow {
    /// The project.
    pub project: ProjectId,
    /// The campaign it belongs to.
    pub campaign: CampaignId,
    /// The record.
    pub record: Uuid,
    /// Who asks.
    pub actor: Actor,
}

/// The yes to a plan, for one of its rows.
///
/// The part checks it by itself before anything goes out, with `plan_holds` of the library `approval-mark`: the mark of
/// [`mine`](Self::mine) is one of the rows, and the yes is for exactly those rows. Then it compares
/// [`PlanRow::says`] with the mark of its record as it is now. So the module `campaigns` could ask for something nobody
/// approved, and would get nothing.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct PlanProof {
    /// The yes.
    pub approval: Approval,
    /// The mark of each row of the plan, in their order.
    pub rows: Vec<Fingerprint>,
    /// What the mark of this row is made of.
    pub mine: PlanRow,
}

/// What a yes to a plan holds of one row.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct PlanRow {
    /// The row.
    pub row: CampaignRowId,
    /// Its kind, as a [`CampaignPart`] names it.
    pub kind: DeclName,
    /// The record.
    pub record: RecordRef,
    /// The mark of what the record says, as [`PartRow::mark`] gave it.
    pub says: Fingerprint,
    /// When it begins.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        with = "time::serde::rfc3339::option"
    )]
    #[schemars(with = "Option<String>", extend("format" = "date-time"))]
    pub at: Option<OffsetDateTime>,
    /// When it ends.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        with = "time::serde::rfc3339::option"
    )]
    #[schemars(with = "Option<String>", extend("format" = "date-time"))]
    pub until: Option<OffsetDateTime>,
    /// The row it waits for.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub after: Option<CampaignRowId>,
    /// The moment the campaign is over. Nothing of it goes out after that.
    #[serde(with = "time::serde::rfc3339")]
    #[schemars(with = "String", extend("format" = "date-time"))]
    pub over_at: OffsetDateTime,
}

/// A record that can come into a plan.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Offer {
    /// The record.
    pub record: Uuid,
    /// Its title.
    pub title: String,
    /// How it stands, in a few words, such as "Draft".
    pub line: String,
}

/// Where a record stands.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum RowStands {
    /// It is not finished, or did not begin.
    NotBegun,
    /// It works now.
    Goes,
    /// It stands still. The sentence says why.
    Held(String),
    /// It did what it was there for.
    Done,
}

/// How far a record is.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct RowCount {
    /// How many are done.
    pub value: u64,
    /// Of how many, where that is known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub of: Option<u64>,
    /// What is counted, as it stands behind the number: "places list you".
    pub words: String,
}

/// A record as a row of the plan shows it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct PartRow {
    /// The record.
    pub record: Uuid,
    /// Its title.
    pub title: String,
    /// Its page, below the address of the project.
    pub address: String,
    /// Where it stands.
    pub stands: RowStands,
    /// How far it is.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub count: Option<RowCount>,
    /// What has to be done before it can go out, a sentence each.
    #[serde(default)]
    pub missing: Vec<String>,
    /// What a person should know or think about, a sentence each.
    #[serde(default)]
    pub to_know: Vec<String>,
    /// The most it can cost, in millionths of a US dollar. Nothing when it costs nothing.
    #[serde(default)]
    pub most_micros: u64,
    /// The mark of everything in it that a yes covers. It changes with each of them.
    pub mark: Fingerprint,
}

/// A text as a person reads it before the yes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ShownText {
    /// What it is: "Text", "Meta description".
    pub label: String,
    /// The whole text, with a line break where a paragraph ends.
    pub text: String,
}

/// What the page for the yes prints of a record.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ShownPart {
    /// Its texts in full, in the order they are read.
    pub texts: Vec<ShownText>,
    /// The mark of what is shown, the same as [`PartRow::mark`] at this moment.
    pub mark: Fingerprint,
}

/// What came of a start, a pause or a stop.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum Told {
    /// It did it. The sentence says what follows from it, where that is more than the word says: "What is online stays
    /// online."
    Did(Option<String>),
    /// It can do nothing here. The sentence says why, and a page prints it.
    Nothing(String),
}

#[cfg(test)]
mod tests {
    use super::*;

    fn article() -> CampaignPart {
        CampaignPart {
            name: DeclName::from_static("content.article"),
            record: RecordKind::from_static("article"),
            word: "Article".to_owned(),
            sentence: "Goes online on its day.".to_owned(),
            order: 10,
            asks: Asks::WithTheCampaign,
            days: RowDays::Moment,
            most: 10,
            needs_people: false,
            makes: MakesOne::FromATitle,
        }
    }

    #[test]
    fn a_kind_says_what_is_wrong_with_it() {
        assert_eq!(article().problems(), Vec::<String>::new());
        let wrong = CampaignPart {
            word: " ".to_owned(),
            sentence: "a".repeat(241),
            most: 0,
            ..article()
        };
        let problems = [
            "its word needs 1 to 40 characters",
            "its sentence needs 1 to 240 characters",
            "a plan holds 1 to 30 rows of a kind",
        ];
        assert_eq!(wrong.problems(), problems);
    }

    #[test]
    fn a_kind_reads_back_from_its_written_form() {
        let json = serde_json::to_value(article()).expect("JSON");
        assert_eq!(json["asks"], "with-the-campaign");
        assert_eq!(json["makes"], "from-a-title");
        let back: CampaignPart = serde_json::from_value(json).expect("a kind");
        assert_eq!(back, article());
    }
}
