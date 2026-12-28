// SPDX-License-Identifier: Apache-2.0
//! How the schedule of a project is doing: its slots by what they wait for, its late slots, and the last day of each
//! engine from its real slots and answers.

use std::collections::BTreeMap;

use ever_pinler_db::{DbErr, TenantTxn};
use sea_orm::entity::prelude::*;
use sea_orm::{QueryOrder, QuerySelect};
use time::OffsetDateTime;

use crate::tables::answers::{answer, slot};
use crate::tables::kinds::{SearchesState, SlotState};

/// The slots of a project by what they wait for.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct Queue {
    /// Due, and not tried yet.
    pub(crate) due: u64,
    /// Waiting for their next attempt after one failed.
    pub(crate) backing_off: u64,
    pub(crate) running: u64,
    /// Slow questions whose answer is collected later.
    pub(crate) collecting: u64,
}

/// The last day of one engine.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Day {
    pub(crate) answered: u64,
    pub(crate) failed: u64,
    pub(crate) late: u64,
    /// Seconds from each question to its answer.
    pub(crate) seconds: Vec<i64>,
    pub(crate) searches_shown: u64,
    /// What the latest answer of the day said of its searches.
    pub(crate) searches: Option<SearchesState>,
}

impl Day {
    /// The middle time from a question to its answer, in seconds.
    pub(crate) fn median_seconds(&self) -> Option<u64> {
        let mut sorted = self.seconds.clone();
        sorted.sort_unstable();
        let middle = sorted.get(sorted.len() / 2)?;
        u64::try_from(*middle).ok()
    }
}

/// The slots of a project that wait, by what they wait for, as of `now`.
pub(crate) async fn queue(
    txn: &TenantTxn,
    project: Uuid,
    now: OffsetDateTime,
) -> Result<Queue, DbErr> {
    let waiting = slot::Entity::find()
        .filter(slot::Column::ProjectId.eq(project))
        .filter(slot::Column::State.is_in([SlotState::Planned, SlotState::Running]))
        .all(txn.conn())
        .await?;
    let mut queue = Queue::default();
    for one in waiting {
        match (one.state, one.attempt, one.ticket.is_some()) {
            (SlotState::Running, _, true) => queue.collecting += 1,
            (SlotState::Running, _, false) => queue.running += 1,
            (_, 0, _) if one.due_at <= now => queue.due += 1,
            (_, 0, _) => {}
            _ => queue.backing_off += 1,
        }
    }
    Ok(queue)
}

/// The late slots of a project since a time, the latest first, at most `most`.
pub(crate) async fn late_since(
    txn: &TenantTxn,
    project: Uuid,
    since: OffsetDateTime,
    most: u64,
) -> Result<Vec<slot::Model>, DbErr> {
    slot::Entity::find()
        .filter(slot::Column::ProjectId.eq(project))
        .filter(slot::Column::State.eq(SlotState::Late))
        .filter(slot::Column::DueAt.gte(since))
        .order_by_desc(slot::Column::DueAt)
        .limit(most)
        .all(txn.conn())
        .await
}

/// The last day of each engine of a project since a time: its slots that came back or not, and its answers.
pub(crate) async fn days(
    txn: &TenantTxn,
    project: Uuid,
    since: OffsetDateTime,
) -> Result<BTreeMap<Uuid, Day>, DbErr> {
    let ended: Vec<(Uuid, SlotState)> = slot::Entity::find()
        .select_only()
        .column(slot::Column::EngineId)
        .column(slot::Column::State)
        .filter(slot::Column::ProjectId.eq(project))
        .filter(slot::Column::DueAt.gte(since))
        .into_tuple()
        .all(txn.conn())
        .await?;
    let mut days: BTreeMap<Uuid, Day> = BTreeMap::new();
    for (engine, state) in ended {
        let day = days.entry(engine).or_default();
        match state {
            SlotState::Answered | SlotState::Refused | SlotState::Empty => day.answered += 1,
            SlotState::Failed => day.failed += 1,
            SlotState::Late => day.late += 1,
            _ => {}
        }
    }
    let answers: Vec<(Uuid, OffsetDateTime, OffsetDateTime, SearchesState)> =
        answer::Entity::find()
            .select_only()
            .column(answer::Column::EngineId)
            .column(answer::Column::AskedAt)
            .column(answer::Column::ReceivedAt)
            .column(answer::Column::SearchesState)
            .filter(answer::Column::ProjectId.eq(project))
            .filter(answer::Column::ReceivedAt.gte(since))
            .order_by_asc(answer::Column::ReceivedAt)
            .into_tuple()
            .all(txn.conn())
            .await?;
    for (engine, asked, received, searches) in answers {
        let day = days.entry(engine).or_default();
        day.seconds.push((received - asked).whole_seconds());
        if searches == SearchesState::Shown {
            day.searches_shown += 1;
        }
        day.searches = Some(searches);
    }
    Ok(days)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_median_is_the_middle_time() {
        let day = |seconds: Vec<i64>| Day {
            seconds,
            ..Day::default()
        };
        assert_eq!(day(Vec::new()).median_seconds(), None);
        assert_eq!(day(vec![30, 4, 9]).median_seconds(), Some(9));
        assert_eq!(day(vec![8, 2, 6, 4]).median_seconds(), Some(6));
    }
}
