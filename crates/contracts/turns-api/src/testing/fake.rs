// SPDX-License-Identifier: Apache-2.0
//! `turns` in memory.

use std::collections::BTreeSet;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use async_trait::async_trait;
use ever_pinler_core::actor::Actor;
use ever_pinler_core::contract::{Answer, Call, Nothing};
use ever_pinler_core::id::{ContactId, WorkspaceId};
use ever_pinler_core::name::TurnKind;
use ever_pinler_core::problem::Problem;
use ever_pinler_core::record::RecordRef;
use ever_pinler_core::transaction::Transaction;
use ever_pinler_projects_api::ProjectId;
use ever_pinler_test_utils::{CountedIds, FakeTransaction, TEST_NOW};
use time::{Duration, OffsetDateTime};

use crate::event::TurnClosed;
use crate::sentence::filled;
use crate::turn::{Closed, HowClosed, Turn, TurnId};
use crate::{AskWaiting, CloseTurn, OpenTurn, TurnForm, TurnsList, unknown_kind};

#[derive(Debug, Clone, Default)]
struct State {
    rows: Vec<(WorkspaceId, Turn)>,
    /// Who may not decide anything.
    viewers: Vec<Actor>,
    closed: Vec<TurnClosed>,
    /// How far the clock moved, a second for each row, so that no two are of the same age.
    seconds: i64,
    /// How many rows were ever opened, for the next id.
    opened: u64,
}

/// The list without a database, with the kinds a build declares. A copy shares the same rows.
#[derive(Debug, Clone, Default)]
pub struct FakeTurns {
    forms: Arc<Vec<TurnForm>>,
    state: Arc<Mutex<State>>,
}

impl FakeTurns {
    /// No row yet, and these kinds.
    #[must_use]
    pub fn new(forms: impl IntoIterator<Item = TurnForm>) -> Self {
        Self {
            forms: Arc::new(forms.into_iter().collect()),
            state: Arc::default(),
        }
    }

    /// From now on this one only looks and decides nothing. Everybody else may decide everything.
    pub fn only_looks(&self, who: Actor) {
        self.state().viewers.push(who);
    }

    /// A person puts a row off, as the page of the module does it.
    pub fn put_off(&self, row: TurnId, until: OffsetDateTime) {
        for (_, turn) in &mut self.state().rows {
            if turn.id == row {
                turn.put_off_until = Some(until);
            }
        }
    }

    /// Erases somebody who had these ids, in one project or everywhere, as the data plan of the module does it.
    pub fn erase_person(
        &self,
        workspace: WorkspaceId,
        ids: &[ContactId],
        project: Option<ProjectId>,
    ) {
        self.state().rows.retain(|(owner, turn)| {
            let is_theirs = turn.contact.is_some_and(|contact| ids.contains(&contact));
            let is_meant = project.is_none_or(|project| project == turn.project);
            *owner != workspace || !is_theirs || !is_meant
        });
    }

    /// Every row of a workspace, closed ones too, in the order of the list.
    #[must_use]
    pub fn rows(&self, workspace: WorkspaceId) -> Vec<Turn> {
        let state = self.state();
        let own = state.rows.iter().filter(|(owner, _)| *owner == workspace);
        let mut own: Vec<Turn> = own.map(|(_, turn)| turn.clone()).collect();
        own.sort_by_key(Turn::place);
        own
    }

    /// The events that were sent when rows closed.
    #[must_use]
    pub fn closed(&self) -> Vec<TurnClosed> {
        self.state().closed.clone()
    }

    fn form(&self, kind: &TurnKind) -> Answer<&TurnForm> {
        let found = self.forms.iter().find(|form| form.kind == *kind);
        found.ok_or_else(|| unknown_kind(kind))
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Changes the rows, and puts them back when the caller undoes its transaction.
    fn change<T>(&self, transaction: &dyn Transaction, change: impl FnOnce(&mut State) -> T) -> T {
        let mut state = self.state();
        let before = state.clone();
        let changed = change(&mut state);
        let shared = Arc::clone(&self.state);
        FakeTransaction::on_undo(transaction, move || {
            *shared.lock().unwrap_or_else(PoisonError::into_inner) = before;
        });
        changed
    }
}

impl State {
    fn find(
        &mut self,
        workspace: WorkspaceId,
        kind: &TurnKind,
        record: &RecordRef,
    ) -> Option<&mut Turn> {
        let mut rows = self.rows.iter_mut();
        let found = rows.find(|(owner, turn)| {
            *owner == workspace && turn.kind == *kind && turn.record == *record
        });
        found.map(|(_, turn)| turn)
    }

    fn tick(&mut self) -> OffsetDateTime {
        self.seconds += 1;
        TEST_NOW + Duration::seconds(self.seconds)
    }
}

/// The row of an open that was never there.
fn new_turn(open: OpenTurn, form: &TurnForm, id: TurnId, now: OffsetDateTime) -> Turn {
    Turn {
        id,
        kind: open.kind,
        project: open.project,
        sentence: filled(&form.sentence, &open.values),
        button: form.button.clone(),
        address: form.address_of(open.record.id),
        record: open.record,
        values: open.values,
        group: form.group,
        area: form.area.clone(),
        due_at: open.due_at,
        contact: open.contact,
        for_whom: open.for_whom,
        opened_at: now,
        put_off_until: None,
        closed: None,
    }
}

/// What a second `open` of the same record does.
fn bring_up_to_date(turn: &mut Turn, open: OpenTurn, form: &TurnForm, now: OffsetDateTime) {
    let changed = turn.values != open.values;
    let is_put_away = |closed: &Closed| closed.how == HowClosed::NotNeeded;
    let stays_away = !changed && turn.closed.as_ref().is_some_and(is_put_away);
    if turn.closed.is_some() && !stays_away {
        *turn = new_turn(open, form, turn.id, now);
        return;
    }
    if changed {
        turn.put_off_until = None;
    }
    turn.sentence = filled(&form.sentence, &open.values);
    turn.values = open.values;
    turn.project = open.project;
    turn.due_at = open.due_at;
    turn.contact = open.contact;
    turn.for_whom = open.for_whom;
}

#[async_trait]
impl TurnsList for FakeTurns {
    async fn open(
        &self,
        call: &Call,
        transaction: &dyn Transaction,
        open: OpenTurn,
    ) -> Answer<Result<Turn, Problem>> {
        let workspace = call.scope()?.workspace();
        let form = self.form(&open.kind)?;
        let open = match open.check(form)? {
            Ok(open) => open,
            Err(problem) => return Ok(Err(problem)),
        };
        let turn = self.change(transaction, |state| {
            let now = state.tick();
            if let Some(turn) = state.find(workspace, &open.kind, &open.record) {
                bring_up_to_date(turn, open, form, now);
                return turn.clone();
            }
            let id = TurnId(CountedIds::nth(0x70B_0000 + state.opened));
            state.opened += 1;
            let turn = new_turn(open, form, id, now);
            state.rows.push((workspace, turn.clone()));
            turn
        });
        Ok(Ok(turn))
    }

    async fn close(
        &self,
        call: &Call,
        transaction: &dyn Transaction,
        close: CloseTurn,
    ) -> Answer<Nothing> {
        let workspace = call.scope()?.workspace();
        self.form(&close.kind)?;
        self.change(transaction, |state| {
            let at = state.tick();
            let Some(turn) = state.find(workspace, &close.kind, &close.record) else {
                return;
            };
            let waited = turn.closed.is_none();
            if !waited && close.how == HowClosed::NotNeeded {
                return;
            }
            turn.closed = Some(Closed {
                how: close.how,
                by: close.actor,
                at,
            });
            let event = TurnClosed {
                turn_id: turn.id,
                project_id: turn.project,
                kind: close.kind,
                record: close.record,
                how: close.how,
            };
            if waited {
                state.closed.push(event);
            }
        });
        Ok(Nothing {})
    }

    async fn waiting(&self, call: &Call, ask: AskWaiting) -> Answer<Vec<Turn>> {
        let workspace = call.scope()?.workspace();
        ask.check()?;
        if self.state().viewers.contains(&ask.who) {
            return Ok(Vec::new());
        }
        let known: BTreeSet<&TurnKind> = self.forms.iter().map(|form| &form.kind).collect();
        let rows = self.rows(workspace).into_iter().filter(|turn| {
            let is_put_off = turn.put_off_until.is_some_and(|until| until > TEST_NOW);
            let waits = turn.closed.is_none() && !is_put_off;
            turn.project == ask.project && waits && known.contains(&turn.kind)
        });
        let limit = usize::try_from(ask.limit).unwrap_or(usize::MAX);
        Ok(rows.take(limit).collect())
    }
}
