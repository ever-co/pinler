// SPDX-License-Identifier: Apache-2.0
//! The list as a person reads it: the entries of the project first, the newest on top, and behind them who is on the list
//! of the whole workspace and is known to this project too. Of those it says that they are there and why, and neither
//! when, nor by whom, nor from which project.

use std::collections::{BTreeMap, BTreeSet};

use ever_pinler_core::contract::Call;
use ever_pinler_db::DbErr;
use ever_pinler_delivery_api::EntryReason;
use ever_pinler_mail_api::Address;
use ever_pinler_people_api::{WhoIs, WrittenAddress};
use ever_pinler_projects_api::ProjectId;
use sea_orm::entity::prelude::*;
use sea_orm::sea_query::{Alias, Expr, ExprTrait as _, Func, LikeExpr, Query, SelectStatement};
use sea_orm::{Condition, QueryOrder as _, QuerySelect as _};
use time::OffsetDateTime;

use super::ask::domains_of;
use super::marks::{Mark, Marks, Name};
use super::{DoNotWrite, Halt, Somebody};
use crate::service::SuppressionService;
use crate::tables::kinds::{BlockLevel, EntryReason as Reason};
use crate::tables::{block, block_mark};

/// How many entries of other projects are looked at in one step.
const STEP: u64 = 500;

/// How many of those steps one page takes at most. A page of a large workspace can be short, and the next one goes on.
const MOST_STEPS: usize = 10;

/// What somebody looks for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Search {
    /// Everything about whoever reads this address.
    Address(Address),
    /// A part of an address or of a domain, in lower case.
    Words(String),
}

impl Search {
    /// A whole address finds what holds for it, and everything else is looked for as a part. Nothing for no words.
    pub(crate) fn read(text: &str) -> Option<Self> {
        let text = text.trim();
        if text.is_empty() {
            return None;
        }
        let address = WrittenAddress::from(text).read();
        Some(address.map_or_else(|_| Self::Words(text.to_lowercase()), Self::Address))
    }

    fn is_about(&self, address: &Address) -> bool {
        match self {
            Self::Address(sought) => sought == address,
            Self::Words(words) => address.as_str().to_lowercase().contains(words),
        }
    }
}

/// How an entry came to the list.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Source {
    /// Somebody typed it here.
    Hand,
    /// It came with a list from elsewhere.
    List,
    /// A mail or an answer caused it.
    Record,
}

/// What an entry has to be like.
#[derive(Debug, Clone, Default)]
pub(crate) struct Filter {
    pub(crate) search: Option<Search>,
    pub(crate) level: Option<BlockLevel>,
    pub(crate) reason: Option<Reason>,
    pub(crate) source: Option<Source>,
    /// Noted at this moment or later.
    pub(crate) since: Option<OffsetDateTime>,
    /// Noted before this moment.
    pub(crate) before: Option<OffsetDateTime>,
}

impl Filter {
    /// Whether only the project that noted an entry can say if it is meant.
    const fn asks_for_what_is_not_said(&self) -> bool {
        self.source.is_some() || self.since.is_some() || self.before.is_some()
    }
}

/// Which entries somebody wants to see.
#[derive(Debug, Clone)]
pub(crate) struct Wanted {
    pub(crate) project: ProjectId,
    /// The entries of every project of the workspace, which only an owner may ask for.
    pub(crate) every_project: bool,
    /// Those that were lifted, instead of those that hold.
    pub(crate) lifted: bool,
    pub(crate) filter: Filter,
    pub(crate) after: Option<After>,
    pub(crate) limit: usize,
}

/// The last one of a page. The next page starts behind it, also when it was lifted since.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum After {
    /// An entry of the project.
    Own { noted_at: OffsetDateTime, id: Uuid },
    /// The last one of the other projects that was looked at. Behind no mark at all they begin.
    Elsewhere(Mark),
}

/// A line of the list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Entry {
    /// One of this project, or of any project for an owner who asked for all. It holds as long as one of its causes does.
    Own {
        /// What the line stands for: the newest cause that was looked for.
        newest: Box<block::Model>,
        /// All of them, the newest first.
        causes: Vec<block::Model>,
    },
    /// Somebody this project knows, whom another project put on the list of the workspace.
    Elsewhere { address: Address, reason: Reason },
}

impl After {
    /// The place as a text.
    pub(crate) fn text(&self) -> String {
        match self {
            Self::Own { noted_at, id } => {
                format!("e.{}.{id}", noted_at.unix_timestamp_nanos() / 1_000)
            }
            Self::Elsewhere(mark) => {
                let mut text = "w.".to_owned();
                for byte in mark {
                    text.push(digit(byte >> 4));
                    text.push(digit(byte & 15));
                }
                text
            }
        }
    }

    /// The place a text names, or nothing when it names none.
    pub(crate) fn read(text: &str) -> Option<Self> {
        if let Some(mark) = text.strip_prefix("w.") {
            let digits: Option<Vec<u8>> = mark.chars().map(value).collect();
            let digits = digits.filter(|digits| digits.len().is_multiple_of(2))?;
            let pairs = digits
                .chunks(2)
                .map(|pair| pair.iter().fold(0, |all, one| all << 4 | one));
            return Some(Self::Elsewhere(pairs.collect()));
        }
        let (micros, id) = text.strip_prefix("e.")?.split_once('.')?;
        let micros: i64 = micros.parse().ok()?;
        let noted_at = OffsetDateTime::from_unix_timestamp_nanos(i128::from(micros) * 1_000);
        Some(Self::Own {
            noted_at: noted_at.ok()?,
            id: Uuid::try_parse(id).ok()?,
        })
    }
}

fn digit(half: u8) -> char {
    char::from_digit(half.into(), 16).unwrap_or('0')
}

fn value(digit: char) -> Option<u8> {
    let value = digit.to_digit(16)?;
    u8::try_from(value).ok()
}

#[derive(Debug, Default)]
pub(crate) struct Page {
    pub(crate) entries: Vec<Entry>,
    /// Where the next page starts. It can be there and lead to nothing.
    pub(crate) next: Option<After>,
}

/// A text in which the signs of a pattern mean themselves.
fn literal(text: &str) -> String {
    let mut literal = String::with_capacity(text.len());
    for letter in text.chars() {
        if matches!(letter, '%' | '_' | '!') {
            literal.push('!');
        }
        literal.push(letter);
    }
    literal
}

/// The columns of an entry, of the one that is looked at or of another one beside it.
type Of<'a> = &'a dyn Fn(block::Column) -> Expr;

/// Whether two causes are heard as one entry: they say the same, and in one project or in all.
fn are_one(of: Of<'_>, other: Of<'_>, separate: bool) -> Condition {
    use block::Column as C;
    let same_audience = of(C::AudienceId).eq(other(C::AudienceId));
    let no_audience = of(C::AudienceId)
        .is_null()
        .and(other(C::AudienceId).is_null());
    let mut for_all = Condition::all().add(of(C::Level).eq(BlockLevel::Workspace));
    if separate {
        for_all = for_all
            .add(of(C::OnlyHere).eq(false))
            .add(other(C::OnlyHere).eq(false));
    }
    let same_project = of(C::ProjectId).eq(other(C::ProjectId));
    Condition::all()
        .add(of(C::Mark).eq(other(C::Mark)))
        .add(of(C::Reason).eq(other(C::Reason)))
        .add(of(C::Level).eq(other(C::Level)))
        .add(same_audience.or(no_audience))
        .add(Condition::any().add(for_all).add(same_project))
}

/// The same for rows that were read.
fn is_one_entry(one: &block::Model, other: &block::Model, separate: bool) -> bool {
    let for_all = one.level == BlockLevel::Workspace;
    let for_all = for_all && !(separate && (one.only_here || other.only_here));
    super::ask::is_same_entry(one, other) && (for_all || one.project_id == other.project_id)
}

impl DoNotWrite<'_> {
    /// The entries somebody may see one by one.
    fn seen(&self, of: Of<'_>, wanted: &Wanted) -> Condition {
        use block::Column as C;
        let workspace = self.txn.scope().workspace();
        let mut seen = Condition::all().add(of(C::WorkspaceId).eq(workspace.uuid()));
        if !wanted.every_project {
            seen = seen.add(of(C::ProjectId).eq(wanted.project.uuid()));
        }
        seen.add(if wanted.lifted {
            of(C::LiftedAt).is_not_null()
        } else {
            of(C::LiftedAt).is_null()
        })
    }

    /// Those of them that are looked for.
    fn sought(&self, of: Of<'_>, wanted: &Wanted, marks: Option<&Marks>) -> Condition {
        use block::Column as C;
        let filter = &wanted.filter;
        let mut sought = self.seen(of, wanted);
        match &filter.search {
            Some(Search::Address(address)) => {
                let companies = domains_of(address).into_iter().map(Name::Company);
                let names = std::iter::once(Name::Address(address)).chain(companies);
                let names: Vec<Name<'_>> = names.collect();
                let theirs = marks.map_or_default(|marks| {
                    let theirs = names.iter().flat_map(|name| marks.every(name));
                    theirs.collect::<Vec<Mark>>()
                });
                let theirs = self.entries_with(block_mark::Column::Mark.is_in(theirs));
                // Whoever was erased is a line without an address, so no address leads to it.
                sought = sought
                    .add(of(C::Id).in_subquery(theirs))
                    .add(of(C::Reason).ne(Reason::Erased));
            }
            Some(Search::Words(words)) => {
                let pattern = LikeExpr::new(format!("%{}%", literal(words))).escape('!');
                let shown = Expr::from(Func::lower(of(C::Shown)));
                sought = sought.add(shown.like(pattern));
            }
            None => {}
        }
        if let Some(level) = filter.level {
            sought = sought.add(of(C::Level).eq(level));
        }
        if let Some(reason) = filter.reason {
            sought = sought.add(of(C::Reason).eq(reason));
        }
        if let Some(since) = filter.since {
            sought = sought.add(of(C::NotedAt).gte(since));
        }
        if let Some(before) = filter.before {
            sought = sought.add(of(C::NotedAt).lt(before));
        }
        let (because, piece) = (of(C::Because), of(C::Piece));
        match filter.source {
            Some(Source::Hand) => sought.add(because.is_null()).add(piece.is_null()),
            Some(Source::List) => sought.add(piece.is_not_null()),
            Some(Source::Record) => sought.add(because.is_not_null()),
            None => sought,
        }
    }

    /// One line for each entry: its newest cause that is looked for. A lifted one stands for itself.
    async fn lines(
        &self,
        wanted: &Wanted,
        marks: Option<&Marks>,
        separate: bool,
    ) -> Result<Vec<block::Model>, DbErr> {
        use block::Column as C;
        let of_this = |column: C| Expr::col((block::Entity, column));
        let mut lines = self.sought(&of_this, wanted, marks);
        if !wanted.lifted {
            let newer = self.newer_cause(&of_this, wanted, marks, separate);
            lines = lines.add(Expr::exists(newer).not());
        }
        if let Some(After::Own { noted_at, id }) = &wanted.after {
            let beside = of_this(C::NotedAt)
                .eq(*noted_at)
                .and(of_this(C::Id).lt(*id));
            lines = lines.add(of_this(C::NotedAt).lt(*noted_at).or(beside));
        }
        block::Entity::find()
            .filter(lines)
            .order_by_desc(C::NotedAt)
            .order_by_desc(C::Id)
            .limit(wanted.limit as u64 + 1)
            .all(self.txn.conn())
            .await
    }

    /// Another cause of the same entry that is looked for too and came later.
    fn newer_cause(
        &self,
        of_this: Of<'_>,
        wanted: &Wanted,
        marks: Option<&Marks>,
        separate: bool,
    ) -> SelectStatement {
        use block::Column as C;
        let newer = |column: C| Expr::col((Alias::new("newer"), column));
        let beside = newer(C::NotedAt)
            .eq(of_this(C::NotedAt))
            .and(newer(C::Id).gt(of_this(C::Id)));
        let came_later = newer(C::NotedAt).gt(of_this(C::NotedAt)).or(beside);
        Query::select()
            .expr(Expr::val(1))
            .from_as(block::Entity, Alias::new("newer"))
            .cond_where(self.sought(&newer, wanted, marks))
            .cond_where(are_one(&newer, of_this, separate))
            .and_where(came_later)
            .to_owned()
    }

    /// The entries behind these lines, with every cause somebody may see.
    async fn with_causes(
        &self,
        lines: Vec<block::Model>,
        wanted: &Wanted,
        separate: bool,
    ) -> Result<Vec<Entry>, DbErr> {
        use block::Column as C;
        if wanted.lifted || lines.is_empty() {
            let alone = lines.into_iter().map(|line| Entry::Own {
                causes: vec![line.clone()],
                newest: Box::new(line),
            });
            return Ok(alone.collect());
        }
        let of_this = |column: C| Expr::col((block::Entity, column));
        let same = C::Mark.is_in(lines.iter().map(|line| line.mark.clone()));
        let rows = block::Entity::find()
            .filter(self.seen(&of_this, wanted).add(same))
            .order_by_desc(C::NotedAt)
            .order_by_desc(C::Id)
            .all(self.txn.conn())
            .await?;
        let entries = lines.into_iter().map(|line| {
            let causes = rows.iter().filter(|row| is_one_entry(row, &line, separate));
            Entry::Own {
                causes: causes.cloned().collect(),
                newest: Box::new(line),
            }
        });
        Ok(entries.collect())
    }

    /// What other projects put on the list of the workspace and holds here too, in the order of the marks.
    async fn noted_elsewhere(
        &self,
        wanted: &Wanted,
        after: &Mark,
        separate: bool,
        theirs: Option<&Vec<Mark>>,
    ) -> Result<Vec<block::Model>, DbErr> {
        use block::Column as C;
        let mut held = self
            .that_hold()
            .add(C::Level.eq(BlockLevel::Workspace))
            .add(C::ProjectId.ne(wanted.project.uuid()))
            .add(C::Company.eq(false))
            .add(C::Shown.is_not_null());
        if separate {
            held = held.add(C::OnlyHere.eq(false));
        }
        held = held.add(C::Mark.gt(after.clone()));
        if let Some(theirs) = theirs {
            let theirs = self.entries_with(block_mark::Column::Mark.is_in(theirs.iter().cloned()));
            held = held.add(C::Id.in_subquery(theirs));
        }
        if let Some(reason) = wanted.filter.reason {
            held = held.add(C::Reason.eq(reason));
        }
        block::Entity::find()
            .filter(held)
            .order_by_asc(C::Mark)
            .order_by_asc(C::Id)
            .limit(STEP)
            .all(self.txn.conn())
            .await
    }

    /// The reasons this project noted itself, by the marks of these entries.
    async fn noted_here(
        &self,
        project: ProjectId,
        marks: impl Iterator<Item = Mark>,
    ) -> Result<BTreeSet<(Mark, EntryReason)>, DbErr> {
        use block::Column as C;
        let own = self
            .that_hold()
            .add(C::ProjectId.eq(project.uuid()))
            .add(C::Level.eq(BlockLevel::Workspace))
            .add(C::Mark.is_in(marks));
        let rows: Vec<(Mark, Reason)> = block::Entity::find()
            .select_only()
            .columns([C::Mark, C::Reason])
            .filter(own)
            .into_tuple()
            .all(self.txn.conn())
            .await?;
        let own = rows.into_iter().map(|(mark, reason)| (mark, reason.into()));
        Ok(own.collect())
    }
}

/// Entries with the same mark. Rows come in the order of their marks.
fn by_mark(rows: Vec<block::Model>) -> BTreeMap<Mark, Vec<block::Model>> {
    let mut groups: BTreeMap<Mark, Vec<block::Model>> = BTreeMap::new();
    for row in rows {
        groups.entry(row.mark.clone()).or_default().push(row);
    }
    groups
}

/// Every address of the person behind some entries.
fn addresses_of(rows: &[block::Model]) -> BTreeSet<String> {
    let every = rows
        .iter()
        .flat_map(|row| row.shown.iter().chain(&row.others));
    every.cloned().collect()
}

/// What this project reads of the entries with one mark: each reason once that it did not note itself, and nothing about
/// somebody it does not know.
fn elsewhere(
    mark: &Mark,
    rows: &[block::Model],
    known: &BTreeMap<String, Address>,
    noted: &BTreeSet<(Mark, EntryReason)>,
) -> Vec<Entry> {
    let addresses = addresses_of(rows);
    let Some(address) = addresses.iter().find_map(|address| known.get(address)) else {
        return Vec::new();
    };
    let reasons = rows.iter().map(|row| EntryReason::from(row.reason));
    let reasons: BTreeSet<EntryReason> = reasons.collect();
    let is_new = |reason: &EntryReason| !noted.contains(&(mark.clone(), *reason));
    let lines = reasons.into_iter().filter(is_new);
    let lines = lines.map(|reason| Entry::Elsewhere {
        address: address.clone(),
        reason: reason.into(),
    });
    lines.collect()
}

impl SuppressionService {
    /// A page of the list.
    pub(crate) async fn page(
        &self,
        call: &Call,
        list: &DoNotWrite<'_>,
        wanted: &Wanted,
    ) -> Result<Page, Halt> {
        let marks = Marks::find(list.cx, list.txn).await?;
        let separate = list.are_separate().await?;
        let mut page = Page::default();
        let is_past_own = matches!(wanted.after, Some(After::Elsewhere(_)));
        if !is_past_own {
            let mut lines = list.lines(wanted, marks.as_ref(), separate).await?;
            if lines.len() > wanted.limit {
                lines.truncate(wanted.limit);
                page.next = lines.last().map(|last| After::Own {
                    noted_at: last.noted_at,
                    id: last.id,
                });
            }
            page.entries = list.with_causes(lines, wanted, separate).await?;
        }
        let only_own = wanted.every_project
            || wanted.lifted
            || wanted.filter.asks_for_what_is_not_said()
            || matches!(wanted.filter.level, Some(level) if level != BlockLevel::Workspace);
        let (Some(marks), None, false) = (marks, &page.next, only_own) else {
            return Ok(page);
        };
        self.add_noted_elsewhere(call, list, wanted, &marks, separate, &mut page)
            .await?;
        Ok(page)
    }

    /// Fills a page with whom this project knows and another one put on the list.
    async fn add_noted_elsewhere(
        &self,
        call: &Call,
        list: &DoNotWrite<'_>,
        wanted: &Wanted,
        marks: &Marks,
        separate: bool,
        page: &mut Page,
    ) -> Result<(), Halt> {
        let theirs = match &wanted.filter.search {
            Some(Search::Address(address)) => Some(marks.every(&Name::Address(address))),
            Some(Search::Words(_)) | None => None,
        };
        let mut after = match &wanted.after {
            Some(After::Elsewhere(mark)) => mark.clone(),
            Some(After::Own { .. }) | None => Mark::new(),
        };
        for _ in 0..MOST_STEPS {
            let found = list
                .noted_elsewhere(wanted, &after, separate, theirs.as_ref())
                .await?;
            let is_last = (found.len() as u64) < STEP;
            let mut groups = by_mark(found);
            if !is_last && groups.len() > 1 {
                // The entries of the last mark may go on behind this step.
                groups.pop_last();
            }
            let known = self.known_addresses(call, list, wanted, &groups).await?;
            let noted = list.noted_here(wanted.project, groups.keys().cloned());
            let noted = noted.await?;
            for (mark, rows) in groups {
                let lines = elsewhere(&mark, &rows, &known, &noted);
                // The lines about one person stay together on a page.
                if !page.entries.is_empty() && page.entries.len() + lines.len() > wanted.limit {
                    page.next = Some(After::Elsewhere(after));
                    return Ok(());
                }
                page.entries.extend(lines);
                after = mark;
            }
            if is_last {
                return Ok(());
            }
        }
        page.next = Some(After::Elsewhere(after));
        Ok(())
    }

    /// The addresses of these entries that the project knows itself and that are looked for.
    async fn known_addresses(
        &self,
        call: &Call,
        list: &DoNotWrite<'_>,
        wanted: &Wanted,
        groups: &BTreeMap<Mark, Vec<block::Model>>,
    ) -> Result<BTreeMap<String, Address>, Halt> {
        let written: BTreeSet<String> = groups
            .values()
            .flat_map(|rows| addresses_of(rows))
            .collect();
        let read = written.into_iter().filter_map(|text| {
            let address = WrittenAddress::from(text.as_str()).read().ok()?;
            let search = wanted.filter.search.as_ref();
            let is_sought = search.is_none_or(|search| search.is_about(&address));
            is_sought.then_some((text, address))
        });
        let read: Vec<(String, Address)> = read.collect();
        let mut known = BTreeMap::new();
        for some in read.chunks(ever_pinler_delivery_api::MAX_PEOPLE) {
            let who = some
                .iter()
                .map(|(_, address)| Some(WhoIs::Address(address.clone())));
            let found = self
                .look_up(call, Some(list.txn), wanted.project, who.collect())
                .await
                .map_err(Halt::Mistake)?;
            let is_known = |somebody: &Somebody| somebody.known.contact.is_some();
            let both = some.iter().cloned().zip(&found);
            known.extend(
                both.filter(|(_, somebody)| is_known(somebody))
                    .map(|(one, _)| one),
            );
        }
        Ok(known)
    }
}

#[cfg(test)]
mod tests {
    use time::macros::datetime;

    use super::*;

    #[test]
    fn a_place_is_read_back_as_it_was_written() {
        let own = After::Own {
            noted_at: datetime!(2026-12-01 09:00:00.123456 UTC),
            id: Uuid::from_u128(7),
        };
        let elsewhere = [Vec::new(), vec![0, 1, 0x7f, 0xff]].map(After::Elsewhere);
        for place in std::iter::once(own).chain(elsewhere) {
            assert_eq!(After::read(&place.text()), Some(place));
        }
        for text in ["", "e.", "e.7", "e.now.7", "w.f", "w.zz", "7"] {
            assert_eq!(After::read(text), None, "{text:?}");
        }
    }

    #[test]
    fn a_search_is_an_address_or_a_part_of_one() {
        let ines = Address::parse("ines@example.com").expect("an address");
        assert_eq!(
            Search::read(" Ines@Example.com "),
            Some(Search::Address(ines))
        );
        let words = Some(Search::Words("example".to_owned()));
        assert_eq!(Search::read("Example"), words);
        assert_eq!(Search::read("  "), None);
        assert_eq!(literal("50%_off!"), "50!%!_off!!");
    }
}
