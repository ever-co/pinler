// SPDX-License-Identifier: Apache-2.0
//! The answers of a filter for a person to read: by the words in them, by what they do with the brand, the newest first
//! or the least positive first.

use ever_pinler_db::{DbErr, TenantTxn};
use sea_orm::entity::prelude::*;
use sea_orm::sea_query::{
    Alias, BinOper, CaseStatement, Expr, ExprTrait as _, Func, FunctionCall, IntoCondition as _,
    SimpleExpr,
};
use sea_orm::{Condition, FromQueryResult, JoinType, QueryOrder, QuerySelect, RelationDef};
use time::{Duration, OffsetDateTime};

use crate::store::figures::{Days, Filter};
use crate::tables::answers::{answer, slot};
use crate::tables::judged::verdict;
use crate::tables::kinds::{MentionState, Tone};

/// What an answer does with the brand.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Told {
    Named,
    NotNamed,
    Refused,
    KnowsNothing,
    /// Nobody has read it for the brand yet, so nobody knows whether it names it.
    NotRead,
}

/// Which answers come first.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Order {
    Newest,
    LeastPositive,
}

/// Where a page ends: the rank of its last answer in the order, when it came, and its id.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Place {
    pub(crate) rank: i32,
    pub(crate) received_at: OffsetDateTime,
    pub(crate) id: Uuid,
}

/// The answers a person asks for.
pub(crate) struct Wanted<'a> {
    pub(crate) project: Uuid,
    pub(crate) brand: Option<Uuid>,
    pub(crate) filter: &'a Filter,
    pub(crate) days: Days,
    /// Words that stand in the answer exactly so, small and large letters taken as the same.
    pub(crate) words: Option<&'a str>,
    pub(crate) told: Option<Told>,
    pub(crate) tone: Option<Tone>,
    pub(crate) order: Order,
    pub(crate) after: Option<Place>,
    pub(crate) most: u64,
}

/// One answer of a page, with what it does with the brand.
#[derive(Debug, Clone, FromQueryResult)]
pub(crate) struct Browsed {
    pub(crate) id: Uuid,
    pub(crate) prompt_id: Uuid,
    pub(crate) engine_id: Uuid,
    pub(crate) country: String,
    pub(crate) language: String,
    pub(crate) asked_at: OffsetDateTime,
    pub(crate) received_at: OffsetDateTime,
    pub(crate) text: String,
    pub(crate) refused: Option<bool>,
    pub(crate) state: Option<MentionState>,
    pub(crate) recommended: Option<bool>,
    pub(crate) tone: Option<Tone>,
    pub(crate) position: Option<i32>,
    pub(crate) passage_start: Option<i32>,
    pub(crate) passage_end: Option<i32>,
    pub(crate) rank: i32,
}

/// What an answer does with the brand, from whether it declined and what the judge ruled, if it has.
pub(crate) const fn told_of(refused: Option<bool>, state: Option<MentionState>) -> Told {
    match (refused, state) {
        (Some(true), _) => Told::Refused,
        (_, None) => Told::NotRead,
        (_, Some(MentionState::Named | MentionState::Unjudged)) => Told::Named,
        (_, Some(MentionState::KnowsNothing)) => Told::KnowsNothing,
        (_, Some(_)) => Told::NotNamed,
    }
}

impl Browsed {
    pub(crate) fn told(&self) -> Told {
        told_of(self.refused, self.state)
    }

    pub(crate) const fn place(&self) -> Place {
        Place {
            rank: self.rank,
            received_at: self.received_at,
            id: self.id,
        }
    }
}

pub(crate) fn to_slot() -> RelationDef {
    answer::Entity::belongs_to(slot::Entity)
        .from(answer::Column::SlotId)
        .to(slot::Column::Id)
        .into()
}

/// To the verdict on the brand. Without a brand no verdict is joined.
pub(crate) fn to_verdict(brand: Uuid) -> RelationDef {
    answer::Entity::belongs_to(verdict::Entity)
        .from(answer::Column::Id)
        .to(verdict::Column::AnswerId)
        .on_condition(move |_, verdicts| {
            Expr::col((verdicts, verdict::Column::CompanyId))
                .eq(brand)
                .into_condition()
        })
        .into()
}

/// The least positive tone first; an answer without a tone comes last.
fn rank(order: Order) -> SimpleExpr {
    let Order::LeastPositive = order else {
        return Expr::val(0);
    };
    let tone = |tone: Tone| Expr::col((verdict::Entity, verdict::Column::Tone)).eq(tone);
    CaseStatement::new()
        .case(tone(Tone::Negative), 0)
        .case(tone(Tone::Mixed), 1)
        .case(tone(Tone::Neutral), 2)
        .case(tone(Tone::Positive), 3)
        .finally(4)
        .into()
}

fn told(told: Told) -> Condition {
    let declined = Condition::any().add(answer::Column::Refused.eq(true));
    let not_declined = Condition::any()
        .add(answer::Column::Refused.is_null())
        .add(answer::Column::Refused.eq(false));
    let named = [MentionState::Named, MentionState::Unjudged];
    let nothing = MentionState::KnowsNothing;
    match told {
        Told::Refused => declined,
        Told::Named => Condition::all()
            .add(not_declined)
            .add(verdict::Column::State.is_in(named)),
        Told::KnowsNothing => Condition::all()
            .add(not_declined)
            .add(verdict::Column::State.eq(nothing)),
        Told::NotNamed => Condition::all().add(not_declined).add(
            // A missing ruling is no ruling, so this leaves out the answers that wait to be read.
            verdict::Column::State.is_not_in([
                MentionState::Named,
                MentionState::Unjudged,
                MentionState::KnowsNothing,
            ]),
        ),
        Told::NotRead => Condition::all()
            .add(not_declined)
            .add(verdict::Column::State.is_null()),
    }
}

/// The answers that say something, or decline: an empty one says nothing, and no figure counts it as answered.
fn came_back() -> Condition {
    Condition::any()
        .add(answer::Column::Refused.eq(true))
        .add(answer::Column::Text.ne(""))
}

/// The time an answer counts for, with its slot joined: when its sample was due, or when an imported one was asked.
pub(crate) fn due() -> FunctionCall {
    Func::coalesce([
        Expr::col((slot::Entity, slot::Column::DueAt)),
        Expr::col((answer::Entity, answer::Column::AskedAt)),
    ])
}

/// The answers of the days, each on the day its figures count it for.
pub(crate) fn of_days(days: Days) -> Condition {
    let starts = days.from.midnight().assume_utc();
    let ends = days.to.midnight().assume_utc() + Duration::DAY;
    Condition::all()
        // Lets the index of a project leave out what came before the period. A sample may be asked shortly before it is due.
        .add(answer::Column::ReceivedAt.gte(starts - Duration::HOUR))
        .add(Expr::expr(due()).gte(starts))
        .add(Expr::expr(due()).lt(ends))
}

fn after(place: Place, order: Order) -> Condition {
    let earlier = Condition::any()
        .add(answer::Column::ReceivedAt.lt(place.received_at))
        .add(
            Condition::all()
                .add(answer::Column::ReceivedAt.eq(place.received_at))
                .add(answer::Column::Id.lt(place.id)),
        );
    match order {
        Order::Newest => earlier,
        Order::LeastPositive => Condition::any()
            .add(Expr::expr(rank(order)).gt(place.rank))
            .add(
                Condition::all()
                    .add(Expr::expr(rank(order)).eq(place.rank))
                    .add(earlier),
            ),
    }
}

/// The answers with these words, small and large letters taken as the same. Every answer of the filter is read for them,
/// so words of plain letters take the folding that knows only those: it is twice as fast as the one for all alphabets.
fn says(words: &str) -> SimpleExpr {
    let letters = Alias::new(if words.is_ascii() { "C" } else { "pg_c_utf8" });
    let small = |text: SimpleExpr| {
        let collate = BinOper::Custom("COLLATE");
        Func::lower(text.binary(collate, Expr::col(letters.clone())))
    };
    let text = Expr::col((answer::Entity, answer::Column::Text));
    let place = Func::cust(Alias::new("strpos"))
        .arg(small(text))
        .arg(small(Expr::val(words)));
    Expr::expr(place).gt(0)
}

/// The next answers a person asks for.
pub(crate) async fn browse(txn: &TenantTxn, wanted: &Wanted<'_>) -> Result<Vec<Browsed>, DbErr> {
    let mut found = answer::Entity::find()
        .select_only()
        .columns([
            answer::Column::Id,
            answer::Column::PromptId,
            answer::Column::EngineId,
            answer::Column::Country,
            answer::Column::Language,
            answer::Column::AskedAt,
            answer::Column::ReceivedAt,
            answer::Column::Text,
            answer::Column::Refused,
        ])
        .columns([
            verdict::Column::State,
            verdict::Column::Recommended,
            verdict::Column::Tone,
            verdict::Column::Position,
            verdict::Column::PassageStart,
            verdict::Column::PassageEnd,
        ])
        .column_as(rank(wanted.order), "rank")
        .join(JoinType::LeftJoin, to_slot())
        .join(
            JoinType::LeftJoin,
            to_verdict(wanted.brand.unwrap_or_default()),
        )
        .filter(answer::Column::ProjectId.eq(wanted.project))
        .filter(of_days(wanted.days))
        .filter(came_back())
        .filter(
            wanted
                .filter
                .of_answers(txn.scope().workspace().uuid(), wanted.project),
        );
    if let Some(words) = wanted.words {
        found = found.filter(says(words));
    }
    if let Some(asked) = wanted.told {
        found = found.filter(told(asked));
    }
    if let Some(tone) = wanted.tone {
        found = found.filter(verdict::Column::Tone.eq(tone));
    }
    if let Some(place) = wanted.after {
        found = found.filter(after(place, wanted.order));
    }
    if wanted.order == Order::LeastPositive {
        found = found.order_by_asc(rank(wanted.order));
    }
    found
        .order_by_desc(answer::Column::ReceivedAt)
        .order_by_desc(answer::Column::Id)
        .limit(wanted.most)
        .into_model::<Browsed>()
        .all(txn.conn())
        .await
}

/// The words read of one answer. An answer is rarely a quarter as long.
const WORDS_READ: i32 = 20_000;

/// The first words of an answer, with its prompt and its place in the order of the answers.
#[derive(Debug, Clone, FromQueryResult)]
pub(crate) struct Words {
    pub(crate) id: Uuid,
    pub(crate) prompt_id: Uuid,
    pub(crate) received_at: OffsetDateTime,
    pub(crate) text: String,
}

/// The next answers of a filter, the latest first: those that came before the last one of the portion before.
pub(crate) async fn latest_words(
    txn: &TenantTxn,
    project: Uuid,
    (filter, days): (&Filter, Days),
    after: Option<(OffsetDateTime, Uuid)>,
    portion: u64,
) -> Result<Vec<Words>, DbErr> {
    let text = Expr::col((answer::Entity, answer::Column::Text));
    let start = Func::cust(Alias::new("left")).arg(text).arg(WORDS_READ);
    let mut found = answer::Entity::find();
    if let Some((received_at, id)) = after {
        let earlier = Condition::any()
            .add(answer::Column::ReceivedAt.lt(received_at))
            .add(
                Condition::all()
                    .add(answer::Column::ReceivedAt.eq(received_at))
                    .add(answer::Column::Id.lt(id)),
            );
        found = found.filter(earlier);
    }
    found
        .select_only()
        .columns([
            answer::Column::Id,
            answer::Column::PromptId,
            answer::Column::ReceivedAt,
        ])
        .column_as(Expr::expr(start), "text")
        .join(JoinType::LeftJoin, to_slot())
        .filter(answer::Column::ProjectId.eq(project))
        .filter(of_days(days))
        .filter(filter.of_answers(txn.scope().workspace().uuid(), project))
        .order_by_desc(answer::Column::ReceivedAt)
        .order_by_desc(answer::Column::Id)
        .limit(portion)
        .into_model::<Words>()
        .all(txn.conn())
        .await
}
