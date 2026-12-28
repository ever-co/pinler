// SPDX-License-Identifier: Apache-2.0
//! `delivery` in memory.

use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use async_trait::async_trait;
use ever_pinler_core::contract::{Answer, Call, CallError};
use ever_pinler_core::id::{ContactId, WorkspaceId};
use ever_pinler_core::problem::Problem;
use ever_pinler_core::transaction::Transaction;
use ever_pinler_people_api::{WrittenAddress, person_not_found};
use ever_pinler_projects_api::ProjectId;
use ever_pinler_test_utils::{CountedIds, FakeTransaction};

use super::list::{Audiences, Cause, List, Noted, Person, Row};
use super::post::Post;
use crate::entry::at_most_500;
use crate::{
    AddEntry, AddedEntry, Addressee, AskBlocks, AskBlocksHere, AskClients, Clients,
    DeliverySuppression, ImportEntries, ImportedEntries, LiftEntry, LiftedBy, LiftedEntry, ReadFor,
    SignedUpAgain, Standing, check_why, entry_not_found, never_lifted, only_an_owner_lifts,
    person_lifts,
};

/// The key of an import in a project.
type ImportKey = (WorkspaceId, ProjectId, String);

#[derive(Debug, Clone, Default)]
pub(super) struct State {
    pub list: List,
    /// The messages, with who sends them.
    pub post: Post,
    /// How many ids of people were given out.
    given: u64,
    /// Projects that leave out addresses several people read.
    without_shared: HashSet<ProjectId>,
    imports: HashMap<ImportKey, (ImportEntries, ImportedEntries)>,
}

/// The delivery without a database and without a mail. A copy shares the same list.
#[derive(Debug, Clone, Default)]
pub struct FakeDelivery {
    state: Arc<Mutex<State>>,
}

impl FakeDelivery {
    /// Makes one person known in a project, with one id for each address. The first is the one they have now. Without an
    /// address they have one id and no address.
    pub fn add_person(
        &self,
        workspace: WorkspaceId,
        project: ProjectId,
        addresses: &[&str],
    ) -> Vec<ContactId> {
        self.know(workspace, project, addresses, false)
    }

    /// The same for somebody made up, to whom nothing is sent.
    pub fn add_example(
        &self,
        workspace: WorkspaceId,
        project: ProjectId,
        address: &str,
    ) -> ContactId {
        self.know(workspace, project, &[address], true)[0]
    }

    /// Makes somebody known in a project under the id another module has for them.
    pub fn add_known(
        &self,
        workspace: WorkspaceId,
        project: ProjectId,
        contact: ContactId,
        address: &str,
    ) {
        let address = WrittenAddress::from(address).read().expect("an address");
        self.state().list.people.push(Person {
            workspace,
            project,
            ids: vec![(contact, Some(address))],
            is_example: false,
        });
    }

    fn know(
        &self,
        workspace: WorkspaceId,
        project: ProjectId,
        addresses: &[&str],
        is_example: bool,
    ) -> Vec<ContactId> {
        let mut state = self.state();
        let read = |text: &&str| WrittenAddress::from(*text).read().expect("an address");
        let mut known: Vec<_> = addresses.iter().map(|text| Some(read(text))).collect();
        if known.is_empty() {
            known.push(None);
        }
        let mut ids = Vec::new();
        for address in known {
            state.given += 1;
            ids.push((
                ContactId(CountedIds::nth(0xC07_0000 + state.given)),
                address,
            ));
        }
        let given = ids.iter().map(|one| one.0).collect();
        state.list.people.push(Person {
            workspace,
            project,
            ids,
            is_example,
        });
        given
    }

    /// Says whether the projects of a workspace are separate clients. A project is one of another workspace once the fake
    /// knows a person there.
    pub fn separate_clients(&self, workspace: WorkspaceId, on: bool) {
        self.state().list.separate_clients(workspace, on);
    }

    /// Says whether a project leaves out addresses several people read, such as `info@`.
    pub fn leave_out_shared(&self, project: ProjectId, on: bool) {
        let mut state = self.state();
        state.without_shared.remove(&project);
        if on {
            state.without_shared.insert(project);
        }
    }

    pub(super) fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Changes everything or nothing, until the transaction is undone.
    pub(super) fn change<T>(
        &self,
        transaction: &dyn Transaction,
        step: impl FnOnce(&mut State) -> Result<T, Problem>,
    ) -> Result<T, Problem> {
        let mut state = self.state();
        let before = state.clone();
        let done = step(&mut state);
        if done.is_err() {
            *state = before;
            return done;
        }
        let shared = Arc::clone(&self.state);
        FakeTransaction::on_undo(transaction, move || {
            *shared.lock().unwrap_or_else(PoisonError::into_inner) = before;
        });
        done
    }
}

impl FakeDelivery {
    /// Changes something that is never refused, until the transaction is undone.
    pub(super) fn always<T>(
        &self,
        transaction: &dyn Transaction,
        step: impl FnOnce(&mut State) -> T,
    ) -> T {
        let mut state = self.state();
        let before = state.clone();
        let done = step(&mut state);
        let shared = Arc::clone(&self.state);
        FakeTransaction::on_undo(transaction, move || {
            *shared.lock().unwrap_or_else(PoisonError::into_inner) = before;
        });
        done
    }
}

impl State {
    pub(super) fn standing(
        &self,
        workspace: WorkspaceId,
        project: ProjectId,
        audiences: Audiences,
        who: Addressee,
    ) -> Standing {
        let asked = self.list.asked(workspace, project, &who);
        let leaves_out = self.without_shared.contains(&project);
        let list = &self.list;
        let found = list.blocks(workspace, (project, audiences), &asked, leaves_out);
        Standing::of(who, found)
    }

    fn import(
        &mut self,
        workspace: WorkspaceId,
        asked: &ImportEntries,
        people: Vec<ReadFor>,
    ) -> Result<ImportedEntries, Problem> {
        let mut new = 0;
        for (line, who) in asked.entries.iter().zip(people) {
            let day = line.on.map(|day| day.midnight().assume_utc());
            let noted = Noted {
                who,
                level: line.level,
                reason: line.reason,
                cause: Cause {
                    project: asked.project,
                    at: day,
                    because: None,
                },
            };
            let (is_new, _) = self.list.note(workspace, noted)?;
            new += u64::from(is_new);
        }
        let stopped = self.block_what_waits();
        Ok(ImportedEntries { new, stopped })
    }

    fn lift(
        &mut self,
        workspace: WorkspaceId,
        asked: LiftEntry,
    ) -> Result<Option<LiftedEntry>, Problem> {
        match asked {
            LiftEntry::ByOwner { entry, why, .. } => {
                let row = self.list.row(workspace, entry);
                let row = row.ok_or_else(entry_not_found)?;
                match row.reason().lifted_by() {
                    LiftedBy::Nobody => return Err(never_lifted()),
                    LiftedBy::ThePerson => return Err(person_lifts()),
                    LiftedBy::Owner => check_why(&why)?,
                }
                Ok(row.lift().then(|| said(row)))
            }
            LiftEntry::SortedWrongly {
                project,
                message,
                actor,
            } => {
                if !actor.is_in_person() {
                    return Err(only_an_owner_lifts());
                }
                let lifted = self.list.sorted_wrongly(workspace, project, &message);
                Ok(lifted.as_ref().map(said))
            }
        }
    }

    fn signed_up_again(
        &mut self,
        workspace: WorkspaceId,
        word: &SignedUpAgain,
    ) -> Result<Vec<LiftedEntry>, Problem> {
        let known = self.list.known(workspace, word.project, word.contact);
        let known = known.ok_or_else(person_not_found)?;
        let place = (word.project, word.audience);
        let rows = self.list.signed_up_again(workspace, place, &known, word.at);
        let mut lifted: Vec<LiftedEntry> = rows.iter().map(said).collect();
        lifted.sort_unstable();
        lifted.dedup();
        Ok(lifted)
    }
}

const fn said(row: &Row) -> LiftedEntry {
    LiftedEntry {
        level: row.level(),
        reason: row.reason(),
    }
}

#[async_trait]
impl DeliverySuppression for FakeDelivery {
    async fn ask(&self, call: &Call, asked: AskBlocks) -> Answer<Vec<Standing>> {
        let workspace = call.scope()?.workspace();
        at_most_500(asked.people.len())?;
        let state = self.state();
        let AskBlocks {
            project,
            audience,
            people,
        } = asked;
        let of_one = |who| state.standing(workspace, project, audience.into(), who);
        Ok(people.into_iter().map(of_one).collect())
    }

    async fn ask_here(
        &self,
        call: &Call,
        _transaction: &dyn Transaction,
        asked: AskBlocksHere,
    ) -> Answer<Standing> {
        let workspace = call.scope()?.workspace();
        let state = self.state();
        Ok(state.standing(workspace, asked.project, asked.audience.into(), asked.who))
    }

    async fn add(
        &self,
        call: &Call,
        transaction: &dyn Transaction,
        asked: AddEntry,
    ) -> Answer<Result<AddedEntry, Problem>> {
        let workspace = call.scope()?.workspace();
        let who = match asked.check()? {
            Ok(who) => who,
            Err(refused) => return Ok(Err(refused)),
        };
        let project = asked.project;
        let noted = Noted {
            who,
            level: asked.level,
            reason: asked.reason,
            cause: Cause {
                project,
                at: Some(asked.at),
                because: asked.because,
            },
        };
        let noted = self.change(transaction, |state| {
            let (is_new, row) = state.list.note(workspace, noted)?;
            Ok((is_new, row, state.block_what_waits()))
        });
        Ok(noted.map(|(is_new, row, stopped)| AddedEntry {
            is_new,
            entry: row.is_made_in(project).then_some(row.id),
            stopped,
        }))
    }

    async fn import(
        &self,
        call: &Call,
        transaction: &dyn Transaction,
        asked: ImportEntries,
    ) -> Answer<Result<ImportedEntries, Problem>> {
        let workspace = call.scope()?.workspace();
        let people = match asked.check()? {
            Ok(people) => people,
            Err(refused) => return Ok(Err(refused)),
        };
        let key = (workspace, asked.project, asked.key.clone());
        let known = self.state().imports.get(&key).cloned();
        if let Some((before, imported)) = known {
            let is_same = (&before.entries, &before.origin) == (&asked.entries, &asked.origin);
            if is_same {
                return Ok(Ok(imported));
            }
            let log = format!("the import {} had other lines before", asked.key);
            return Err(CallError::permanent("key_in_use", log));
        }
        Ok(self.change(transaction, |state| {
            let imported = state.import(workspace, &asked, people)?;
            state.imports.insert(key, (asked, imported));
            Ok(imported)
        }))
    }

    async fn lift(
        &self,
        call: &Call,
        transaction: &dyn Transaction,
        asked: LiftEntry,
    ) -> Answer<Result<Option<LiftedEntry>, Problem>> {
        let workspace = call.scope()?.workspace();
        Ok(self.change(transaction, |state| state.lift(workspace, asked)))
    }

    async fn signed_up_again(
        &self,
        call: &Call,
        transaction: &dyn Transaction,
        word: SignedUpAgain,
    ) -> Answer<Result<Vec<LiftedEntry>, Problem>> {
        let workspace = call.scope()?.workspace();
        Ok(self.change(transaction, |state| state.signed_up_again(workspace, &word)))
    }

    async fn clients(
        &self,
        call: &Call,
        _transaction: &dyn Transaction,
        asked: AskClients,
    ) -> Answer<Clients> {
        let workspace = call.scope()?.workspace();
        let state = self.state();
        let is_theirs = state.list.is_elsewhere(workspace, asked.project);
        let separate = is_theirs || state.list.are_separate(workspace);
        Ok(Clients { separate })
    }
}
