// SPDX-License-Identifier: Apache-2.0
//! The list of the fake: whom an entry is about, and what holds for whom.

use ever_pinler_core::id::{ContactId, WorkspaceId};
use ever_pinler_core::problem::Problem;
use ever_pinler_core::record::RecordRef;
use ever_pinler_mail_api::Address;
use ever_pinler_people_api::{CompanyDomain, person_not_found};
use ever_pinler_projects_api::ProjectId;
use ever_pinler_subscribers_api::AudienceId;
use ever_pinler_test_utils::CountedIds;
use time::OffsetDateTime;

use crate::{Addressee, Block, BlockReason, EntryId, EntryReason, Level, LiftedBy, ReadFor};

/// A person as the fake knows them.
#[derive(Debug, Clone)]
pub(super) struct Person {
    pub workspace: WorkspaceId,
    pub project: ProjectId,
    /// Every id they have in this project, each with the address it was made for. The first is the one of now.
    pub ids: Vec<(ContactId, Option<Address>)>,
    pub is_example: bool,
}

/// What brought an entry about.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Cause {
    pub project: ProjectId,
    pub at: Option<OffsetDateTime>,
    pub because: Option<RecordRef>,
}

/// The audiences whose "I leave" counts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Audiences {
    /// For an answer and for service mail.
    NoneOfThem,
    /// For its newsletter.
    One(AudienceId),
    /// For a letter to somebody who left any of them.
    Every,
}

impl From<Option<AudienceId>> for Audiences {
    fn from(audience: Option<AudienceId>) -> Self {
        audience.map_or(Self::NoneOfThem, Self::One)
    }
}

/// Whom an entry is about.
#[derive(Debug, Clone, Default)]
pub(super) struct Subject {
    contact: Option<ContactId>,
    address: Option<Address>,
    /// Every other address they had when it was noted. A "no" is about the person, and holds for each of them everywhere.
    others: Vec<Address>,
    company: Option<CompanyDomain>,
}

impl Subject {
    /// The same entry has the same address. Only somebody without one is known by their id.
    fn is_same(&self, other: &Self) -> bool {
        if self.address.is_none() && other.address.is_none() {
            return (&self.contact, &self.company) == (&other.contact, &other.company);
        }
        self.address == other.address
    }
}

#[derive(Debug, Clone)]
pub(super) struct Row {
    pub id: EntryId,
    workspace: WorkspaceId,
    subject: Subject,
    level: Level,
    /// The one project it holds for, or nothing for all of them.
    only: Option<ProjectId>,
    reason: EntryReason,
    /// The project that made it.
    made_in: ProjectId,
    causes: Vec<Cause>,
    is_lifted: bool,
}

/// What is about to be noted.
#[derive(Debug, Clone)]
pub(super) struct Noted {
    pub who: ReadFor,
    pub level: Level,
    pub reason: EntryReason,
    pub cause: Cause,
}

/// Somebody who is asked about, with every id and address they have.
#[derive(Debug, Clone, Default)]
pub(super) struct Asked {
    address: Option<Address>,
    addresses: Vec<Address>,
    ids: Vec<ContactId>,
    is_example: bool,
}

#[derive(Debug, Clone, Default)]
pub(super) struct List {
    pub people: Vec<Person>,
    /// Workspaces whose projects are separate clients.
    separate: Vec<WorkspaceId>,
    rows: Vec<Row>,
}

impl Row {
    fn is_about(&self, asked: &Asked) -> bool {
        let of_theirs = |address: &Address| asked.addresses.contains(address);
        if let Some(company) = &self.subject.company {
            return asked.address.as_ref().is_some_and(|one| company.has(one));
        }
        if self.reason.is_of_the_address() {
            return self.subject.address.is_some() && self.subject.address == asked.address;
        }
        let is_their_id = self
            .subject
            .contact
            .is_some_and(|id| asked.ids.contains(&id));
        let mut own = self.subject.address.iter().chain(&self.subject.others);
        is_their_id || own.any(of_theirs)
    }

    fn holds_in(&self, project: ProjectId, audiences: Audiences) -> bool {
        let is_for_project = self.only.is_none_or(|one| one == project);
        let is_for_audience = match (self.level, audiences) {
            (Level::Audience(left), Audiences::One(asked)) => left == asked,
            (Level::Audience(_), Audiences::NoneOfThem) => false,
            _ => true,
        };
        !self.is_lifted && is_for_project && is_for_audience
    }

    /// What a project reads of it.
    fn seen_from(&self, project: ProjectId) -> Block {
        let own = self.causes.iter().filter(|cause| cause.project == project);
        let first = own.min_by_key(|cause| (cause.at.is_none(), cause.at));
        Block {
            company: self.subject.company.is_some(),
            here: first.is_some(),
            entry: (first.is_some() && self.made_in == project).then_some(self.id),
            since: first.and_then(|cause| cause.at),
            because: first.and_then(|cause| cause.because.clone()),
            ..Block::plain(self.level, self.reason.into())
        }
    }

    /// Forgets some of what brought it about. Without a cause it no longer holds.
    fn forget(&mut self, is_over: impl Fn(&Cause) -> bool) -> bool {
        self.causes.retain(|cause| !is_over(cause));
        self.is_lifted = self.causes.is_empty();
        self.is_lifted
    }
}

impl List {
    pub(super) fn are_separate(&self, workspace: WorkspaceId) -> bool {
        self.separate.contains(&workspace)
    }

    /// Whether somebody or something of another workspace is known in this project.
    pub(super) fn is_elsewhere(&self, workspace: WorkspaceId, project: ProjectId) -> bool {
        let mut people = self.people.iter();
        people.any(|person| person.project == project && person.workspace != workspace)
    }

    /// Turns separate clients on or off. What was noted before keeps holding for all, also after it was off for a while.
    pub(super) fn separate_clients(&mut self, workspace: WorkspaceId, on: bool) {
        self.separate.retain(|one| *one != workspace);
        if on {
            self.separate.push(workspace);
            return;
        }
        for row in &mut self.rows {
            if row.workspace == workspace && row.level == Level::Workspace {
                row.only = None;
            }
        }
    }

    /// Somebody by an id of this project, or nothing when it does not know them.
    pub(super) fn known(
        &self,
        workspace: WorkspaceId,
        project: ProjectId,
        id: ContactId,
    ) -> Option<Asked> {
        let person = self.people.iter().find(|person| {
            let is_here = (person.workspace, person.project) == (workspace, project);
            is_here && person.ids.iter().any(|(own, _)| *own == id)
        })?;
        // A mail goes to the address they have now, whichever of their ids somebody kept.
        let (_, now) = person.ids.first()?;
        Some(Asked::of(person, now.clone()))
    }

    /// Whoever is asked about. Somebody unknown has no address.
    pub(super) fn asked(
        &self,
        workspace: WorkspaceId,
        project: ProjectId,
        who: &Addressee,
    ) -> Asked {
        let address = match who {
            Addressee::Contact(id) => {
                return self.known(workspace, project, *id).unwrap_or_default();
            }
            Addressee::Address(address) => address.read().ok(),
        };
        let Some(address) = address else {
            return Asked::default();
        };
        let known = self.people.iter().find(|person| {
            let is_here = (person.workspace, person.project) == (workspace, project);
            let mut own = person.ids.iter().filter_map(|(_, own)| own.as_ref());
            is_here && own.any(|own| *own == address)
        });
        match known {
            Some(person) => Asked::of(person, Some(address)),
            None => Asked {
                addresses: vec![address.clone()],
                address: Some(address),
                ..Asked::default()
            },
        }
    }

    /// Everything that speaks against writing to somebody.
    pub(super) fn blocks(
        &self,
        workspace: WorkspaceId,
        place: (ProjectId, Audiences),
        asked: &Asked,
        leaves_out_shared: bool,
    ) -> Vec<Block> {
        let (project, audiences) = place;
        let own = self.rows.iter().filter(|row| row.workspace == workspace);
        let hold = own.filter(|row| row.holds_in(project, audiences) && row.is_about(asked));
        let mut blocks: Vec<Block> = hold.map(|row| row.seen_from(project)).collect();
        let found = [
            (asked.is_example, BlockReason::Example),
            (asked.address.is_none(), BlockReason::NoAddress),
            (
                leaves_out_shared && asked.is_shared(),
                BlockReason::SharedAddress,
            ),
        ];
        for (holds, reason) in found {
            if holds {
                blocks.push(Block::plain(Level::Project, reason));
            }
        }
        blocks
    }

    /// Notes one and says whether it is new, with its row.
    pub(super) fn note(
        &mut self,
        workspace: WorkspaceId,
        noted: Noted,
    ) -> Result<(bool, Row), Problem> {
        let project = noted.cause.project;
        let subject = self.subject(workspace, project, noted.who)?;
        let is_separate = self.are_separate(workspace) && noted.reason.is_of_one_client();
        let holds_for_all = noted.level == Level::Workspace && !is_separate;
        let only = (!holds_for_all).then_some(project);
        let same = self.rows.iter_mut().find(|row| {
            let place = (row.workspace, row.level, row.only, row.reason);
            let is_same_place = place == (workspace, noted.level, only, noted.reason);
            is_same_place && !row.is_lifted && row.subject.is_same(&subject)
        });
        if let Some(row) = same {
            if !row.causes.contains(&noted.cause) {
                row.causes.push(noted.cause);
            }
            return Ok((false, row.clone()));
        }
        let count = self.rows.len() as u64;
        let row = Row {
            id: EntryId(CountedIds::nth(0xB10C_0000 + count)),
            workspace,
            subject,
            level: noted.level,
            only,
            reason: noted.reason,
            made_in: project,
            causes: vec![noted.cause],
            is_lifted: false,
        };
        self.rows.push(row.clone());
        Ok((true, row))
    }

    fn subject(
        &self,
        workspace: WorkspaceId,
        project: ProjectId,
        who: ReadFor,
    ) -> Result<Subject, Problem> {
        match who {
            ReadFor::Contact(id) => {
                let known = self.known(workspace, project, id);
                let known = known.ok_or_else(person_not_found)?;
                Ok(Subject {
                    contact: Some(id),
                    address: known.address,
                    others: known.addresses,
                    company: None,
                })
            }
            ReadFor::Address(address) => Ok(Subject {
                address: Some(address),
                ..Subject::default()
            }),
            ReadFor::Company(domain) => Ok(Subject {
                company: Some(domain),
                ..Subject::default()
            }),
        }
    }

    pub(super) fn row(&mut self, workspace: WorkspaceId, id: EntryId) -> Option<&mut Row> {
        let mut rows = self.rows.iter_mut();
        rows.find(|row| row.workspace == workspace && row.id == id)
    }

    /// Takes back what the sorting of one answer brought about.
    pub(super) fn sorted_wrongly(
        &mut self,
        workspace: WorkspaceId,
        project: ProjectId,
        message: &RecordRef,
    ) -> Option<Row> {
        let is_over =
            |cause: &Cause| cause.project == project && cause.because.as_ref() == Some(message);
        let row = self.rows.iter_mut().find(|row| {
            let is_of_the_person = row.reason.lifted_by() == LiftedBy::ThePerson;
            let holds = row.workspace == workspace && !row.is_lifted;
            holds && is_of_the_person && row.causes.iter().any(is_over)
        })?;
        row.forget(is_over).then(|| row.clone())
    }

    /// Takes back what somebody said before they confirmed that they want mail again.
    pub(super) fn signed_up_again(
        &mut self,
        workspace: WorkspaceId,
        place: (ProjectId, AudienceId),
        asked: &Asked,
        confirmed_at: OffsetDateTime,
    ) -> Vec<Row> {
        let (project, audience) = place;
        let mut lifted = Vec::new();
        for row in &mut self.rows {
            let is_theirs = row.workspace == workspace
                && row.reason.lifted_by() == LiftedBy::ThePerson
                && row.holds_in(project, Audiences::One(audience))
                && row.is_about(asked);
            let is_over = |cause: &Cause| cause.at.is_none_or(|at| at <= confirmed_at);
            if is_theirs && row.forget(is_over) {
                lifted.push(row.clone());
            }
        }
        lifted
    }
}

impl Asked {
    /// The address they were asked for with.
    pub(super) fn address(&self) -> Option<Address> {
        self.address.clone()
    }

    fn of(person: &Person, address: Option<Address>) -> Self {
        Self {
            address,
            addresses: person.ids.iter().filter_map(|one| one.1.clone()).collect(),
            ids: person.ids.iter().map(|one| one.0).collect(),
            is_example: person.is_example,
        }
    }

    /// Whether several people read this address.
    fn is_shared(&self) -> bool {
        let name = self.address.as_ref().map(Address::as_str);
        let name = name.and_then(|text| text.split_once('@'));
        name.is_some_and(|(name, _)| ["info", "sales", "office"].contains(&name))
    }
}

impl Row {
    pub(super) const fn reason(&self) -> EntryReason {
        self.reason
    }

    pub(super) const fn level(&self) -> Level {
        self.level
    }

    pub(super) fn is_made_in(&self, project: ProjectId) -> bool {
        self.made_in == project
    }

    /// An owner takes it back. Says whether it held until now.
    pub(super) const fn lift(&mut self) -> bool {
        let held = !self.is_lifted;
        self.is_lifted = true;
        held
    }
}
