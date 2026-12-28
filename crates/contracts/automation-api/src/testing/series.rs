// SPDX-License-Identifier: Apache-2.0
//! What every implementation of `automation.series@1` holds to. The module and the fake run the same suite:
//!
//! ```ignore
//! #[tokio::test]
//! async fn a_series_goes_mail_by_mail() {
//!     series::going(&ModuleBench::new().await).await;
//! }
//! ```
//!
//! Each function wants a bench of its own.

use std::sync::Arc;

use async_trait::async_trait;
use ever_pinler_approvals_api::{Approval, Approver, Covers, Fingerprint, GoOn, People};
use ever_pinler_core::actor::Actor;
use ever_pinler_core::contract::{Answer, Call};
use ever_pinler_core::id::ContactId;
use ever_pinler_core::name::ModuleId;
use ever_pinler_core::principal::Workspace;
use ever_pinler_core::problem::Problem;
use ever_pinler_core::record::{RecordKind, RecordRef};
use ever_pinler_inbox_api::GroupId;
use ever_pinler_people_api::SnapshotId;
use ever_pinler_projects_api::ProjectId;
use ever_pinler_test_utils::{CountedIds, TEST_NOW, Transactions, call_in, two_workspaces};
use serde_json::{Value, json};

use crate::{
    AutomationSeries, ChangeSeries, LeaveOut, LetGo, MailAsItIs, MailLeftOut, PageOfSeries,
    ReadSeries, RunStep, SaveSeries, Saved, SeriesChanged, SeriesMail, SeriesNow, SeriesPerson,
    SeriesState, SeriesWait, SeriesWaits, StartSeries, Started, StepId, StepStands, WhyLeftOut,
};

mod apart;
mod basics;
mod line;
mod merging;
mod people;
mod times;
mod yes;

pub use apart::{keeping_apart, undoing};
pub use basics::{
    dropping_a_draft, going, reading_the_first_yes, refusing, saving, standing_in_a_plan, starting,
};
pub use line::{holding_the_line, not_knowing, pausing, pausing_by_itself, stopping_for_good};
pub use merging::{
    merging_too_soon, merging_what_is_sent, merging_who_is_through, merging_who_left,
};
pub use people::{asking_the_step, at_different_places, one_person_twice, who_stands_where};
pub use times::{keeping_a_distance, telling_the_time};
pub use yes::{
    asking_each, asking_the_owner, changing_a_text, changing_back, changing_who_gets_it,
    leaving_out, leaving_out_late, reading_the_yes,
};

/// How many people every series here is for.
const PEOPLE: u32 = 3;

/// The group of one mail, another one for each mail of each record.
fn group_of(record: &RecordRef, id: &StepId) -> GroupId {
    // What follows the id spreads the difference between two ids over the whole number.
    let name = format!("{record}:{id}:its-group");
    let number = name.bytes().fold(7_u64, |number, byte| {
        number.wrapping_mul(1_000_003).wrapping_add(byte.into())
    });
    GroupId(CountedIds::nth(number >> 16))
}

/// Some people who never change.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Group {
    /// Their snapshot.
    pub snapshot: SnapshotId,
    /// Who they are, in the order of their ids.
    pub people: Vec<ContactId>,
}

/// What a suite needs of the thing it tests: its service, and what stands around it.
#[async_trait]
pub trait Bench: Transactions {
    /// The service under test.
    fn series(&self) -> Arc<dyn AutomationSeries>;

    /// The mark of this, made as the thing under test makes one.
    fn mark(&self, of: &Value) -> Fingerprint;

    /// Makes a project in this workspace, and the workspace when it is not there. Its sender sends at any hour. The step
    /// `emails.send` is told one `text` there, and is done at once.
    async fn add_project(&self, workspace: &Workspace) -> ProjectId;

    /// A snapshot of so many people whom nobody knew before and whom every mail reaches.
    async fn add_snapshot(&self, workspace: &Workspace, project: ProjectId, people: u32) -> Group;

    /// Lets so many hours pass from [`TEST_NOW`] on, and then does everything that is due.
    async fn pass(&self, hours: u32);

    /// Every `automation.series.waits.v1` of this workspace so far, in its order.
    async fn told(&self, workspace: &Workspace) -> Vec<SeriesWaits>;

    /// What the step `emails.send` was asked to do for this workspace so far, each once, in its order.
    async fn asked(&self, workspace: &Workspace) -> Vec<RunStep>;

    /// Somebody writes this text anew, so it has another mark from now on.
    async fn rewrite(&self, workspace: &Workspace, text: &str);

    /// Somebody takes the last change of this text back, so it has the mark it had before.
    async fn write_back(&self, workspace: &Workspace, text: &str);

    /// The mail with this text goes to another audience from now on, while the settings of the step stay as they are.
    async fn move_audience(&self, workspace: &Workspace, text: &str);

    /// Somebody changes the sender of the project, such as its name, so it has another mark from now on.
    async fn change_sender(&self, workspace: &Workspace, project: ProjectId);

    /// From now on each mail to this person waits so many hours in the line before it leaves. With 0 it leaves at once again.
    async fn waits_in_line(&self, workspace: &Workspace, contact: ContactId, hours: u32);

    /// The mail service takes the mail to this person that waits in the line. Nobody hears what became of it before its hours
    /// are over, and then it left.
    async fn hand_over(&self, workspace: &Workspace, contact: ContactId);

    /// The answer about the mail that the mail service has for this person is lost. Nobody will know whether it went, and the
    /// module has heard so.
    async fn lose_the_answer(&self, workspace: &Workspace, contact: ContactId);

    /// Two people of the project turn out to be one, and `stays` is the id they keep. It is over when the module has heard of
    /// it and done what follows.
    async fn merge(
        &self,
        workspace: &Workspace,
        project: ProjectId,
        goes: ContactId,
        stays: ContactId,
    );

    /// This person answers a mail of the project, and the module has heard of it.
    async fn answers(&self, workspace: &Workspace, project: ProjectId, contact: ContactId);

    /// The address of this person takes no mail any more, and the module has heard of it.
    async fn bounces(&self, workspace: &Workspace, project: ProjectId, contact: ContactId);

    /// The sender of the project stops, and the module has heard of it.
    async fn stop_sender(&self, workspace: &Workspace, project: ProjectId);
}

/// A record of another module, which has a series.
fn record(number: u64) -> RecordRef {
    let (module, kind) = (
        ModuleId::from_static("campaigns"),
        RecordKind::from_static("row"),
    );
    RecordRef::new(module, kind, CountedIds::nth(0x5E1_0000 + number))
}

fn step(id: &str) -> StepId {
    StepId::parse(id).expect("an id of a step")
}

/// A mail with this id, so many hours after the one before. [`Desk::wants`] gives it its group.
fn mail(id: &str, hours: u16) -> SeriesMail {
    let with = json!({ "text": format!("text-{id}") });
    SeriesMail {
        id: step(id),
        group: GroupId(CountedIds::nth(0)),
        wait: (hours > 0).then_some(SeriesWait::Hours(hours)),
        with: with.as_object().cloned().expect("an object"),
        asks_owner: false,
    }
}

/// The same mail, which waits for its owner.
fn asks(mail: SeriesMail) -> SeriesMail {
    SeriesMail {
        asks_owner: true,
        ..mail
    }
}

/// One at once, one two days later, one a day after that.
fn three_mails() -> Vec<SeriesMail> {
    vec![mail("a", 0), mail("b", 48), mail("c", 24)]
}

/// Somebody who asks, and the project they ask from.
struct Desk<'a, B> {
    bench: &'a B,
    service: Arc<dyn AutomationSeries>,
    workspace: Workspace,
    project: ProjectId,
    call: Call,
}

/// One change of a series, for the cases that try each of them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Change {
    Pause,
    GoOn,
    Stop,
}

impl<'a, B: Bench> Desk<'a, B> {
    async fn new(bench: &'a B) -> Self {
        let [acme, _] = two_workspaces();
        let project = bench.add_project(&acme).await;
        Self::at(bench, acme, project)
    }

    fn at(bench: &'a B, workspace: Workspace, project: ProjectId) -> Self {
        Self {
            bench,
            service: bench.series(),
            call: call_in(&workspace),
            workspace,
            project,
        }
    }

    fn wants(&self, record: &RecordRef, mut mails: Vec<SeriesMail>) -> SaveSeries {
        for mail in &mut mails {
            mail.group = group_of(record, &mail.id);
        }
        SaveSeries {
            project: self.project,
            record: record.clone(),
            time_zone: "UTC".to_owned(),
            mails,
            actor: Actor::LocalOwner,
        }
    }

    async fn ask_to_save(&self, asked: SaveSeries) -> Answer<Result<Saved, Problem>> {
        let transaction = self.bench.begin(self.workspace.id).await;
        let saved = self.service.save(&self.call, &transaction, asked).await;
        self.bench.keep(transaction).await;
        saved
    }

    async fn save(&self, record: &RecordRef, mails: Vec<SeriesMail>) -> Saved {
        let saved = self.ask_to_save(self.wants(record, mails)).await;
        saved.expect("an answer").expect("a series")
    }

    async fn group(&self) -> Group {
        let bench = self.bench;
        bench
            .add_snapshot(&self.workspace, self.project, PEOPLE)
            .await
    }

    /// What a yes to the whole series covers, as it is now.
    async fn covers(&self, record: &RecordRef, group: &Group, go_on: GoOn) -> Covers {
        let now = self.read(record).await;
        let mails: Vec<MailAsItIs> = now
            .mails
            .into_iter()
            .filter_map(|one| one.as_it_is)
            .collect();
        Covers {
            go_on,
            ..covers(&mails, now.mark, group.snapshot)
        }
    }

    /// A yes to the whole series as it is now.
    async fn yes(&self, record: &RecordRef, group: &Group, go_on: GoOn) -> Approval {
        self.yes_to(self.covers(record, group, go_on).await)
    }

    fn yes_to(&self, covers: Covers) -> Approval {
        let mark = self
            .bench
            .mark(&serde_json::to_value(&covers).expect("JSON"));
        Approval::issue(covers, mark, Approver::LocalOwner, TEST_NOW)
    }

    fn starts(&self, record: &RecordRef, approval: Approval) -> StartSeries {
        StartSeries {
            project: self.project,
            record: record.clone(),
            approval,
            in_plan: None,
            actor: Actor::LocalOwner,
        }
    }

    async fn start(&self, asked: StartSeries) -> Answer<Result<Started, Problem>> {
        let transaction = self.bench.begin(self.workspace.id).await;
        let started = self.service.start(&self.call, &transaction, asked).await;
        self.bench.keep(transaction).await;
        started
    }

    /// Starts a series that is saved, for these people. The first mail is out when it has no wait.
    async fn runs_for(&self, record: &RecordRef, group: &Group, go_on: GoOn) {
        let yes = self.yes(record, group, go_on).await;
        let started = self.start(self.starts(record, yes)).await;
        started.expect("an answer").expect("it starts");
        self.bench.pass(0).await;
    }

    /// Saves these mails for this record and starts them.
    async fn runs(&self, record: &RecordRef, mails: Vec<SeriesMail>, go_on: GoOn) -> Group {
        self.save(record, mails).await;
        let group = self.group().await;
        self.runs_for(record, &group, go_on).await;
        group
    }

    async fn ask_to_change(
        &self,
        transaction: &B::Transaction,
        record: &RecordRef,
        change: Change,
    ) -> Result<SeriesChanged, Problem> {
        let asked = ChangeSeries {
            project: self.project,
            record: record.clone(),
            actor: Actor::LocalOwner,
        };
        let service = &self.service;
        let changed = match change {
            Change::Pause => service.pause(&self.call, transaction, asked).await,
            Change::GoOn => service.go_on(&self.call, transaction, asked).await,
            Change::Stop => service.stop(&self.call, transaction, asked).await,
        };
        changed.expect("an answer")
    }

    /// How the series stands after this, and how many mails were taken back or are with the mail service.
    async fn changes(
        &self,
        record: &RecordRef,
        change: Change,
    ) -> Result<(SeriesState, u32, u32), Problem> {
        let transaction = self.bench.begin(self.workspace.id).await;
        let changed = self.ask_to_change(&transaction, record, change).await;
        self.bench.keep(transaction).await;
        changed.map(|one| (one.state, one.taken_back, one.handed_over))
    }

    async fn change(&self, record: &RecordRef, change: Change) -> Result<SeriesState, Problem> {
        let changed = self.changes(record, change).await;
        changed.map(|(state, _, _)| state)
    }

    /// The right yes to one mail of a series, for the people it started with.
    async fn lets_go(&self, record: &RecordRef, id: &str, group: &Group) -> LetGo {
        let now = self.read(record).await;
        let mut mails = now.mails.into_iter().filter(|mail| mail.id == step(id));
        let mail = mails.next().and_then(|mail| mail.as_it_is);
        let mail = mail.expect("a mail with its text");
        let mark = mail.mark.clone();
        LetGo {
            project: self.project,
            record: record.clone(),
            step: step(id),
            approval: self.yes_to(covers(&[mail], mark, group.snapshot)),
            actor: Actor::LocalOwner,
        }
    }

    async fn ask_to_let_go(&self, asked: LetGo) -> Result<StepStands, Problem> {
        let transaction = self.bench.begin(self.workspace.id).await;
        let stands = self.service.let_go(&self.call, &transaction, asked).await;
        self.bench.keep(transaction).await;
        stands.expect("an answer")
    }

    async fn let_go(
        &self,
        record: &RecordRef,
        id: &str,
        group: &Group,
    ) -> Result<StepStands, Problem> {
        self.ask_to_let_go(self.lets_go(record, id, group).await)
            .await
    }

    fn leaves_out(&self, record: &RecordRef, id: &str, reason: WhyLeftOut) -> LeaveOut {
        LeaveOut {
            project: self.project,
            record: record.clone(),
            step: step(id),
            reason,
            actor: Actor::LocalOwner,
        }
    }

    async fn ask_to_leave_out(&self, asked: LeaveOut) -> Result<MailLeftOut, Problem> {
        let transaction = self.bench.begin(self.workspace.id).await;
        let service = &self.service;
        let left_out = service.leave_out(&self.call, &transaction, asked).await;
        self.bench.keep(transaction).await;
        left_out.expect("an answer")
    }

    async fn leave_out(&self, record: &RecordRef, id: &str) -> Result<StepStands, Problem> {
        let asked = self.leaves_out(record, id, WhyLeftOut::ByOwner);
        let left_out = self.ask_to_leave_out(asked).await;
        left_out.map(|one| one.stands)
    }

    async fn ask_to_read(&self, record: &RecordRef) -> Result<SeriesNow, Problem> {
        let asked = ReadSeries {
            project: self.project,
            record: record.clone(),
        };
        let now = self.service.read(&self.call, asked).await;
        now.expect("an answer")
    }

    async fn read(&self, record: &RecordRef) -> SeriesNow {
        self.ask_to_read(record).await.expect("a series")
    }

    async fn ask_for_people(
        &self,
        record: &RecordRef,
        after: Option<ContactId>,
        limit: u32,
    ) -> Answer<Result<Vec<SeriesPerson>, Problem>> {
        let asked = PageOfSeries {
            project: self.project,
            record: record.clone(),
            after,
            limit,
        };
        self.service.people(&self.call, asked).await
    }

    async fn people(&self, record: &RecordRef) -> Vec<SeriesPerson> {
        let people = self.ask_for_people(record, None, PEOPLE).await;
        people.expect("an answer").expect("a series")
    }

    /// To how many people each mail went out.
    async fn sent(&self, record: &RecordRef) -> Vec<u32> {
        let now = self.read(record).await;
        now.mails.iter().map(|mail| mail.sent).collect()
    }

    async fn stands(&self, record: &RecordRef) -> Vec<StepStands> {
        let now = self.read(record).await;
        now.mails.iter().map(|mail| mail.stands).collect()
    }

    /// The mails that went to this person, by their texts, in their order.
    async fn mails_to(&self, contact: ContactId) -> Vec<String> {
        let asked = self.bench.asked(&self.workspace).await;
        let theirs = asked.iter().filter(|step| step.contact == Some(contact));
        let texts = theirs.filter_map(|step| step.settings.get("text")?.as_str());
        texts.map(str::to_owned).collect()
    }
}

/// What a yes to these mails covers, with this mark as its plan.
fn covers(mails: &[MailAsItIs], plan: Fingerprint, snapshot: SnapshotId) -> Covers {
    let texts = mails.iter().flat_map(|mail| mail.sends.texts.clone());
    let people = People::Snapshot {
        snapshot: snapshot.0,
        count: PEOPLE,
    };
    Covers {
        people: Some(people),
        sender: mails.first().map(|mail| mail.sends.sender.mark.clone()),
        plan: Some(plan),
        ..Covers::texts(texts.collect())
    }
}

fn code<T: std::fmt::Debug>(answer: Answer<T>) -> String {
    answer.expect_err("a mistake").code.into_owned()
}
