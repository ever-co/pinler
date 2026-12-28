// SPDX-License-Identifier: Apache-2.0
//! A record of any module as one line: for the search, the chat, the timeline of a person and the inbox. Whoever shows
//! them asks with [`ModuleContext::cards`].

use std::collections::BTreeMap;
use std::sync::Arc;

use ever_pinler_core::async_trait;
use ever_pinler_core::name::{ModuleId, RecordKind};
use ever_pinler_core::principal::Principal;
use ever_pinler_core::problem::Problem;
use ever_pinler_core::record::RecordRef;
use ever_pinler_core::scope::TenantScope;
use ever_pinler_http::ApiResult;
use ever_pinler_projects_api::ProjectId;
use futures_util::future::join_all;
use uuid::Uuid;

use crate::context::ModuleContext;
use crate::directory::Unavailable;
use crate::others::{Lines, Neighbour};

/// How many records one question names at most, and how many a search finds.
pub const MAX_CARDS: usize = 100;

/// A record as one line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Card {
    /// The record.
    pub id: Uuid,
    /// The project it belongs to.
    pub project: ProjectId,
    /// What a person calls it.
    pub title: String,
    /// One line more about it.
    pub line: String,
    /// Its page, below the address of the project.
    pub address: String,
    /// How it stands, in a word or two, where the record has a state.
    pub state: Option<String>,
}

/// Reads the records of one kind. It runs in the context of its own module. What the caller may not see is left out and
/// not mentioned.
#[async_trait]
pub trait Cards: Send + Sync + 'static {
    /// The cards of these records of a project, in any order.
    async fn read(
        &self,
        cx: &ModuleContext,
        caller: &Principal,
        project: ProjectId,
        ids: &[Uuid],
    ) -> ApiResult<Vec<Card>>;

    /// The cards of the records of a project whose name holds these words, the best first, up to `limit`. A kind that
    /// nobody searches finds none.
    async fn find(
        &self,
        cx: &ModuleContext,
        caller: &Principal,
        project: ProjectId,
        words: &str,
        limit: usize,
    ) -> ApiResult<Vec<Card>> {
        let _ = (cx, caller, project, words, limit);
        Ok(Vec::new())
    }
}

/// A kind of record others may show as one line.
#[derive(Clone)]
pub struct CardDecl {
    /// The kind of record.
    pub record: RecordKind,
    /// What a person calls one of them, such as "E-mail".
    pub title: String,
    /// Reads them.
    pub cards: Arc<dyn Cards>,
}

impl std::fmt::Debug for CardDecl {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "CardDecl({})", self.record)
    }
}

/// What came of asking for the card of a record.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CardAnswer {
    /// The card.
    Card(Card),
    /// There is none for this caller in this project: the record is gone, belongs elsewhere or is not theirs to see. Which
    /// of these it is stays unsaid.
    Nothing,
    /// Its module did not answer. The reason goes to the log, and the page says that this one could not be read.
    NotRead(Unavailable),
}

/// The records of one kind that a search found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FoundCards {
    /// The module they belong to.
    pub module: ModuleId,
    /// Their kind.
    pub record: RecordKind,
    /// What a person calls one of them.
    pub title: String,
    /// The cards, or why this kind could not be searched, for the log.
    pub answer: Result<Lines<Card>, Unavailable>,
}

/// The records of every module as cards, from [`ModuleContext::cards`].
#[derive(Debug, Clone, Copy)]
pub struct AllCards<'a>(&'a ModuleContext);

impl ModuleContext {
    /// The records of the modules of this installation, each as one line.
    #[must_use]
    pub const fn cards(&self) -> AllCards<'_> {
        AllCards(self)
    }
}

impl AllCards<'_> {
    /// The cards of these records of one project, one answer for each and in the order asked. All modules are asked at
    /// once, each has two seconds, and one that fails or is off stops no other.
    pub async fn show(
        self,
        caller: &Principal,
        project: ProjectId,
        records: &[RecordRef],
    ) -> ApiResult<Vec<CardAnswer>> {
        if records.len() > MAX_CARDS {
            let sentence = format!("Ask for at most {MAX_CARDS} records at once.");
            return Err(Problem::bad_request(sentence).into());
        }
        let neighbours = self.0.neighbours(&TenantScope::of(caller)).await?;
        let mut asked = Vec::new();
        for (kind, ids) in by_kind(records) {
            asked.push(read(&neighbours, caller, project, kind, ids));
        }
        let found: BTreeMap<Kind<'_>, Result<Known, Unavailable>> =
            join_all(asked).await.into_iter().collect();
        Ok(records.iter().map(|one| answer_of(&found, one)).collect())
    }

    /// The records of a project whose name holds these words, by kind, up to `limit` of each. Asked in the same way.
    pub async fn find(
        self,
        caller: &Principal,
        project: ProjectId,
        words: &str,
        limit: usize,
    ) -> Result<Vec<FoundCards>, Unavailable> {
        let limit = limit.min(MAX_CARDS);
        let neighbours = self.0.neighbours(&TenantScope::of(caller)).await?;
        let mut declared = Vec::new();
        for neighbour in &neighbours {
            let kinds = neighbour.module.cards().into_iter();
            declared.extend(kinds.map(|decl| (neighbour, decl)));
        }
        let mut asked = Vec::new();
        for (neighbour, decl) in &declared {
            let cards = &decl.cards;
            let found = cards.find(&neighbour.cx, caller, project, words, limit);
            asked.push(neighbour.read(found));
        }
        let answers = declared.iter().zip(join_all(asked).await);
        let found = answers.map(|((neighbour, decl), cards)| FoundCards {
            module: neighbour.module.id(),
            record: decl.record.clone(),
            title: decl.title.clone(),
            answer: cards.map(|cards| Lines::up_to(limit, of_project(cards, project))),
        });
        Ok(found.collect())
    }
}

/// A kind of record of one module.
type Kind<'a> = (&'a ModuleId, &'a RecordKind);

/// The cards a module gave, by the id of their record.
type Known = BTreeMap<Uuid, Card>;

fn by_kind(records: &[RecordRef]) -> BTreeMap<Kind<'_>, Vec<Uuid>> {
    let mut kinds: BTreeMap<Kind<'_>, Vec<Uuid>> = BTreeMap::new();
    for record in records {
        let ids = kinds.entry((&record.module, &record.kind)).or_default();
        ids.push(record.id);
    }
    kinds
}

/// Asks the module of this kind for the cards of these records.
async fn read<'a>(
    neighbours: &[Neighbour],
    caller: &Principal,
    project: ProjectId,
    kind: Kind<'a>,
    ids: Vec<Uuid>,
) -> (Kind<'a>, Result<Known, Unavailable>) {
    let (module, record) = kind;
    let mut found = neighbours.iter().filter(|one| one.module.id() == *module);
    let Some(neighbour) = found.next() else {
        return (kind, Err(Unavailable::NotInstalled));
    };
    let mut declared = neighbour.module.cards().into_iter();
    let Some(decl) = declared.find(|one| one.record == *record) else {
        return (kind, Err(Unavailable::NotInstalled));
    };
    let cards = decl.cards.read(&neighbour.cx, caller, project, &ids);
    let known = neighbour.read(cards).await.map(|cards| {
        let own = of_project(cards, project).into_iter();
        own.map(|card| (card.id, card)).collect()
    });
    (kind, known)
}

/// A module that answers with a record of another project shows nothing by it.
fn of_project(mut cards: Vec<Card>, project: ProjectId) -> Vec<Card> {
    cards.retain(|card| card.project == project);
    cards
}

fn answer_of(
    found: &BTreeMap<Kind<'_>, Result<Known, Unavailable>>,
    record: &RecordRef,
) -> CardAnswer {
    match found.get(&(&record.module, &record.kind)) {
        Some(Ok(cards)) => match cards.get(&record.id) {
            Some(card) => CardAnswer::Card(card.clone()),
            None => CardAnswer::Nothing,
        },
        Some(Err(why)) => CardAnswer::NotRead(why.clone()),
        None => CardAnswer::NotRead(Unavailable::NotInstalled),
    }
}
