// SPDX-License-Identifier: Apache-2.0
//! The service `automation.series@1`: a series of mails that belongs to a record of another module.

mod mails;
mod now;
mod people;

use ever_pinler_approvals_api::{Approval, Fingerprint, People, approval_outdated};
use ever_pinler_core::actor::Actor;
use ever_pinler_core::contract;
use ever_pinler_core::contract::{Answer, CallError};
use ever_pinler_core::problem::{FieldProblem, Problem};
use ever_pinler_core::record::RecordRef;
use ever_pinler_people_api::SnapshotId;
use ever_pinler_projects_api::ProjectId;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::described::Sends;
use crate::enrol::AutomationId;

pub use mails::{
    ClockTime, HOURS_BETWEEN_MAILS, LONGEST_SERIES_DAYS, LONGEST_WAIT_DAYS, MAX_SERIES_MAILS,
    NoClockTime, NoStepId, STEP_ID_LENGTH, SeriesMail, SeriesWait, StepId, missing_in,
};
pub use now::{
    LeftOutFor, MailAsItIs, MailNow, PausedFor, SeriesNow, SeriesPeople, SeriesState, StepStands,
    WhyLeftOut,
};
pub use people::{MAX_SERIES_PAGE, PageOfSeries, PersonStands, SeriesPerson};

/// How many days before a mail its owner is asked for a yes, when the mail waits for one.
pub const ASKED_DAYS_AHEAD: u32 = 2;

/// A series as its owner wants it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct SaveSeries {
    /// The project.
    pub project: ProjectId,
    /// The record it belongs to, such as a row of a campaign. A record has one series, so this is its name from here on.
    pub record: RecordRef,
    /// The time zone that its days and its times of day are meant in, such as `Europe/Lisbon`. The caller takes it from the
    /// project when it saves. A person says yes to these times, so when the project moves to another zone later, the series
    /// stays in this one until it is saved again.
    pub time_zone: String,
    /// The mails in their order, each with the wait before it.
    pub mails: Vec<SeriesMail>,
    /// Who changes it.
    pub actor: Actor,
}

/// What the mark of a series is made of.
#[derive(Serialize)]
struct Marked<'a> {
    record: &'a RecordRef,
    time_zone: &'a str,
    mails: &'a [SeriesMail],
    sends: &'a [Option<Sends>],
    stops: u32,
}

impl SaveSeries {
    /// Refuses two mails with one id and two with one group, which are mistakes of the caller. Of two mails in one group the
    /// second would go to nobody. Whoever implements [`AutomationSeries`] asks this first.
    pub fn check(&self) -> Answer<()> {
        for (place, mail) in self.mails.iter().enumerate() {
            let before = &self.mails[..place];
            if before.iter().any(|one| one.id == mail.id) {
                let log = format!("two mails of the series have the id {}", mail.id);
                return Err(CallError::permanent("wrong_step", log));
            }
            if let Some(other) = before.iter().find(|one| one.group == mail.group) {
                let log = format!("the mails {} and {} have one group", other.id, mail.id);
                return Err(CallError::permanent("wrong_group", log));
            }
        }
        Ok(())
    }

    /// What the mark of this series is made of: all of it but who saved it. So a yes to one record starts no other one, and any
    /// change needs a new yes.
    ///
    /// `sends` is what each mail sends, in their order, as the step `emails.send` describes it now. So the mark changes with
    /// the words, the sender and the audience behind the settings too. `stops` is how often the series was stopped before it
    /// ever ran, so that a yes from before a stop starts nothing.
    #[must_use]
    pub fn marked<'a>(
        &'a self,
        sends: &'a [Option<Sends>],
        stops: u32,
    ) -> impl Serialize + use<'a> {
        Marked {
            record: &self.record,
            time_zone: &self.time_zone,
            mails: &self.mails,
            sends,
            stops,
        }
    }
}

/// A series that is kept.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Saved {
    /// The automation it is. Its page stands there, and somebody can leave it like any other one.
    pub automation: AutomationId,
    /// The mark of the whole of it. The yes of the owner is for this mark.
    pub mark: Fingerprint,
    /// What has to be done before it can start, each at its place. It never keeps a series from being saved.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub missing: Vec<FieldProblem>,
}

/// A series that is to start, with the yes to it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct StartSeries {
    /// The project.
    pub project: ProjectId,
    /// The record it belongs to.
    pub record: RecordRef,
    /// The yes. It names the people, as a snapshot. When it asks before each mail, every mail but the first waits for its
    /// owner, whatever was saved.
    pub approval: Approval,
    /// Where the series stands in the plan, when the yes is for several records together. Without it the yes is for the mark
    /// of the series alone.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub in_plan: Option<RowOfPlan>,
    /// Who answers for it.
    pub actor: Actor,
}

/// One row of a plan that is approved as a whole.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct RowOfPlan {
    /// The mark of each row, in the order of the plan.
    pub rows: Vec<Fingerprint>,
    /// What the mark of this row was made of. Its member `mark` is the mark of the series.
    pub mine: Value,
}

impl StartSeries {
    /// The people the yes is for, and how many they are. A yes for anybody else than a snapshot is a mistake of the caller,
    /// because everybody in a series of a record starts together.
    pub fn people(&self) -> Answer<(SnapshotId, u32)> {
        let Some(People::Snapshot { snapshot, count }) = self.approval.covers().people else {
            let log = "the yes to a series is not for the people of a snapshot";
            return Err(CallError::permanent("wrong_people", log));
        };
        Ok((SnapshotId(snapshot), count))
    }

    /// Refuses a yes that is not for the series as it is now: for another mark, without the texts or the sender of one of its
    /// mails, or for fewer people than the snapshot holds.
    ///
    /// `plan_holds` is the function of that name in the library `approval-mark`, which this crate cannot ask.
    pub fn check_yes(
        &self,
        now: &SeriesAsItIs<'_>,
        plan_holds: impl FnOnce(&Approval, &[Fingerprint], &Value) -> bool,
    ) -> Result<(), Problem> {
        let covers = self.approval.covers();
        let is_for_this = match &self.in_plan {
            None => covers.plan.as_ref() == Some(now.mark),
            Some(row) => {
                let mark = row.mine.get("mark").and_then(Value::as_str);
                let names_this = mark == Some(now.mark.as_str());
                names_this && plan_holds(&self.approval, &row.rows, &row.mine)
            }
        };
        let names_the_mails = now.sends.iter().all(|sends| sends.is_in(covers));
        let is_for_all = match covers.people {
            Some(People::Snapshot { count, .. }) => now.people <= count,
            _ => false,
        };
        if is_for_this && names_the_mails && is_for_all {
            return Ok(());
        }
        Err(approval_outdated())
    }
}

/// A series at the moment somebody starts it, for [`StartSeries::check_yes`].
#[derive(Debug, Clone, Copy)]
pub struct SeriesAsItIs<'a> {
    /// The mark of the whole of it, made once more.
    pub mark: &'a Fingerprint,
    /// What each mail sends.
    pub sends: &'a [Sends],
    /// How many people the snapshot holds.
    pub people: u32,
}

/// A series that runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Started {
    /// The automation it is.
    pub automation: AutomationId,
    /// How many people the snapshot holds. They come in one after the other. [`SeriesPeople::came_in`] counts them, and
    /// [`SeriesPeople::not_in`] says who did not and why.
    pub people: u32,
}

/// A series that is paused, goes on or is stopped.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ChangeSeries {
    /// The project.
    pub project: ProjectId,
    /// The record it belongs to.
    pub record: RecordRef,
    /// Who changes it.
    pub actor: Actor,
}

/// What a pause, its end or a stop did.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct SeriesChanged {
    /// How the series stands now.
    pub state: SeriesState,
    /// How many mails were queued and do not go out. After a pause they stand in the line again once the series goes on, and
    /// after a stop never.
    pub taken_back: u32,
    /// How many mails the mail service has already, though nobody heard yet what became of them. They can still arrive, so
    /// none of them counts as taken back.
    pub handed_over: u32,
}

/// The yes to one mail of a series that waits for its owner.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct LetGo {
    /// The project.
    pub project: ProjectId,
    /// The record it belongs to.
    pub record: RecordRef,
    /// The mail.
    pub step: StepId,
    /// The yes. Its plan is the [mark of the mail](MailAsItIs::mark), its people are the snapshot that the series started
    /// with, and it names the texts and the sender. The mail goes out under it.
    pub approval: Approval,
    /// Who answers for it.
    pub actor: Actor,
}

impl LetGo {
    /// Refuses a yes that is not for this mail as it is now, or not for the people the series started with.
    pub fn check_yes(&self, mail: &MailAsItIs, started_with: SnapshotId) -> Result<(), Problem> {
        let covers = self.approval.covers();
        let is_for_them = match covers.people {
            Some(People::Snapshot { snapshot, .. }) => snapshot == started_with.0,
            _ => false,
        };
        if is_for_them && mail.is_still(&self.approval) {
            return Ok(());
        }
        Err(approval_outdated())
    }
}

/// One mail of a series that does not go out, such as one whose day passed in a pause.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct LeaveOut {
    /// The project.
    pub project: ProjectId,
    /// The record it belongs to.
    pub record: RecordRef,
    /// The mail.
    pub step: StepId,
    /// Why.
    pub reason: WhyLeftOut,
    /// Who leaves it out.
    pub actor: Actor,
}

/// What came of [`LeaveOut`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct MailLeftOut {
    /// How the mail stands now.
    pub stands: StepStands,
    /// How many of it were queued and will not go out any more.
    pub taken_back: u32,
    /// How many of it the mail service has already. They can still arrive.
    pub handed_over: u32,
}

/// The series to read.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ReadSeries {
    /// The project.
    pub project: ProjectId,
    /// The record it belongs to.
    pub record: RecordRef,
}

contract! {
    /// Runs a series of mails for the record of another module, which keeps the page, the words and the yes.
    ///
    /// Every change works in the transaction of the caller. The record names the series, so a call can be repeated without a
    /// key. A record without a series is refused with [`automation_not_found`](crate::automation_not_found).
    ///
    /// A yes to a mail holds for everybody the series started with, also for those who come to the mail later. Before a mail
    /// goes to somebody, the module asks the step `emails.send` once more what it sends. When the words, the sender or the
    /// audience are not those of the yes any more, the mail [waits for its owner](StepStands::Asks) again.
    ///
    /// Two ids of one person are one person here, so each mail goes to them once. [`MERGED`](crate::MERGED) says what becomes of
    /// two stays when somebody finds out later.
    pub trait AutomationSeries = "automation.series" @ 1, Service {
        /// Keeps the series of a record, and says what is missing before it can start.
        ///
        /// As often as the owner wants until it starts, and after that never again:
        /// [`already_started`](crate::already_started). Whoever wants to change it makes another record. A time zone that
        /// nobody knows is a mistake of the caller: [`wrong_time_zone`](crate::wrong_time_zone).
        fn save(in transaction, SaveSeries) -> Result<Saved, Problem> as "save", resend Safe;

        /// Starts it for the people of the yes.
        ///
        /// Refused with [`check_automation`](crate::check_automation) while something is missing, with
        /// [`snapshot_not_found`](ever_pinler_people_api::snapshot_not_found), and with [`approval_outdated`] for a yes to
        /// anything else than the series as it is now, as [`StartSeries::check_yes`] says it. One that was stopped before it
        /// ran is refused so too, until it is saved again and has a new yes.
        ///
        /// It starts once: the same yes again changes nothing, and another one is refused with
        /// [`already_started`](crate::already_started).
        fn start(in transaction, StartSeries) -> Result<Started, Problem> as "start", resend Safe;

        /// Lets nobody go on, and holds the mails that are queued, in the same transaction. Time passes meanwhile. One that does
        /// not run stays as it is.
        fn pause(in transaction, ChangeSeries) -> Result<SeriesChanged, Problem> as "pause", resend Safe;

        /// Ends the pause. What fell due meanwhile goes one mail at a time, never two to one person within
        /// [`HOURS_BETWEEN_MAILS`]. One that is over does not begin again.
        fn go_on(in transaction, ChangeSeries) -> Result<SeriesChanged, Problem> as "go-on", resend Safe;

        /// Ends it for everybody, for good. What is queued is taken back in the same transaction.
        fn stop(in transaction, ChangeSeries) -> Result<SeriesChanged, Problem> as "stop", resend Safe;

        /// Says yes to one mail that waits for its owner, for everybody who comes to it, now or later.
        ///
        /// One that was left out stays left out, and this says so. Refused with [`not_running`](crate::not_running) before
        /// the start, with [`step_not_found`](crate::step_not_found), and with [`approval_outdated`] for a yes to anything
        /// else, as [`LetGo::check_yes`] says it.
        fn let_go(in transaction, LetGo) -> Result<StepStands, Problem> as "let-go", resend Safe;

        /// Leaves out one mail for everybody who did not get it yet, now or later, whether it waits for its owner, has its yes
        /// or goes by itself. What is queued of it is taken back in the same transaction. They go on with the next one.
        ///
        /// Answers [`Goes`](StepStands::Goes) and changes nothing when nobody waits for it and nobody can still come to it.
        /// Refused with [`not_running`](crate::not_running) before the start and with
        /// [`step_not_found`](crate::step_not_found).
        fn leave_out(in transaction, LeaveOut) -> Result<MailLeftOut, Problem> as "leave-out", resend Safe;

        /// How it stands, with the numbers of people and of each mail.
        fn read(ReadSeries) -> Result<SeriesNow, Problem> as "read", resend Safe;

        /// Where each person of the snapshot stands, page by page in the order of their ids. Nobody before the start.
        fn people(PageOfSeries) -> Result<Vec<SeriesPerson>, Problem> as "people", resend Safe;
    }
}

#[cfg(test)]
mod tests {
    use ever_pinler_approvals_api::{Approver, Covers, PurposeKind};
    use ever_pinler_core::contract::{Contract, Resend};
    use ever_pinler_core::name::ModuleId;
    use ever_pinler_core::record::RecordKind;
    use ever_pinler_inbox_api::{GroupId, SenderId};
    use ever_pinler_subscribers_api::AudienceId;
    use serde_json::json;
    use time::OffsetDateTime;
    use uuid::Uuid;

    use super::*;
    use crate::StepSender;

    fn record(number: u128) -> RecordRef {
        let kind = RecordKind::from_static("row");
        RecordRef::new(
            ModuleId::from_static("sample"),
            kind,
            Uuid::from_u128(number),
        )
    }

    fn mark(digit: char) -> Fingerprint {
        Fingerprint::parse(digit.to_string().repeat(64)).expect("a mark")
    }

    fn mail(id: &str, group: u128) -> SeriesMail {
        SeriesMail {
            id: StepId::parse(id).expect("an id"),
            group: GroupId(Uuid::from_u128(group)),
            wait: None,
            with: serde_json::Map::new(),
            asks_owner: false,
        }
    }

    fn sends(text: char, sender: char) -> Sends {
        Sends {
            purpose: PurposeKind::Marketing,
            texts: vec![mark(text)],
            sender: StepSender {
                id: SenderId(Uuid::from_u128(3)),
                mark: mark(sender),
            },
            audience: Some(AudienceId(Uuid::from_u128(4))),
        }
    }

    fn series(record: RecordRef, mails: Vec<SeriesMail>) -> SaveSeries {
        SaveSeries {
            project: ProjectId(Uuid::nil()),
            record,
            time_zone: "UTC".to_owned(),
            mails,
            actor: Actor::LocalOwner,
        }
    }

    fn start(covers: Covers, in_plan: Option<RowOfPlan>) -> StartSeries {
        let now = OffsetDateTime::UNIX_EPOCH;
        StartSeries {
            project: ProjectId(Uuid::nil()),
            record: record(1),
            approval: Approval::issue(covers, mark('f'), Approver::LocalOwner, now),
            in_plan,
            actor: Actor::LocalOwner,
        }
    }

    /// A yes to two texts of one sender for three people, with this mark as its plan.
    fn alone(plan: char) -> Covers {
        let snapshot = Uuid::from_u128(5);
        Covers {
            people: Some(People::Snapshot { snapshot, count: 3 }),
            sender: Some(mark('b')),
            plan: Some(mark(plan)),
            ..Covers::texts(vec![mark('a'), mark('c')])
        }
    }

    #[test]
    fn every_change_is_in_the_transaction_of_the_caller() {
        let operations = <dyn AutomationSeries as Contract>::operations();
        let told: Vec<(&str, bool)> = operations
            .iter()
            .map(|one| (one.name.as_str(), one.in_transaction))
            .collect();
        let expected = [
            ("save", true),
            ("start", true),
            ("pause", true),
            ("go-on", true),
            ("stop", true),
            ("let-go", true),
            ("leave-out", true),
            ("read", false),
            ("people", false),
        ];
        assert_eq!(told, expected);
        assert!(operations.iter().all(|one| one.resend == Resend::Safe));
    }

    #[test]
    fn an_id_and_a_group_stand_for_one_mail() {
        let once = series(record(1), vec![mail("a1", 1), mail("a2", 2)]);
        assert_eq!(once.check(), Ok(()));
        let one_id = vec![mail("a1", 1), mail("a2", 2), mail("a1", 3)];
        let one_group = vec![mail("a1", 1), mail("a2", 2), mail("a3", 1)];
        let table = [
            (
                one_id,
                "wrong_step",
                "two mails of the series have the id a1",
            ),
            (
                one_group,
                "wrong_group",
                "the mails a1 and a3 have one group",
            ),
        ];
        for (mails, code, log) in table {
            let mistake = series(record(1), mails).check().expect_err("one for two");
            assert_eq!((&*mistake.code, &*mistake.log), (code, log));
        }
    }

    #[test]
    fn the_mark_is_made_of_everything_but_who_saved_it() {
        let made_of = |one: &SaveSeries, sends: &[Option<Sends>], stops| {
            serde_json::to_value(one.marked(sends, stops)).expect("JSON")
        };
        let words = [Some(sends('a', 'b'))];
        let of = |one: &SaveSeries| made_of(one, &words, 0);
        let first = series(record(1), vec![mail("a1", 1)]);
        let mut by_somebody_else = first.clone();
        by_somebody_else.actor = Actor::OperatorKey;
        assert_eq!(of(&first), of(&by_somebody_else));
        let mut elsewhere = first.clone();
        "Europe/Berlin".clone_into(&mut elsewhere.time_zone);
        let others = [
            series(record(2), vec![mail("a1", 1)]),
            series(record(1), vec![mail("a2", 1)]),
            series(record(1), vec![mail("a1", 2)]),
            elsewhere,
        ];
        for other in others {
            assert_ne!(of(&first), of(&other), "{other:?}");
        }
        assert_ne!(of(&first), made_of(&first, &words, 1), "stopped once");
        for other in [[None], [Some(sends('c', 'b'))], [Some(sends('a', 'c'))]] {
            assert_ne!(of(&first), made_of(&first, &other, 0), "{other:?}");
        }
    }

    #[test]
    fn a_yes_is_for_the_series_or_for_the_plan_it_stands_in() {
        let (now, mails) = (mark('a'), [sends('a', 'b'), sends('c', 'b')]);
        let now = SeriesAsItIs {
            mark: &now,
            sends: &mails,
            people: 3,
        };
        let never = |_: &Approval, _: &[Fingerprint], _: &Value| unreachable!("no plan of rows");
        assert_eq!(start(alone('a'), None).check_yes(&now, never), Ok(()));
        let refused = start(alone('b'), None).check_yes(&now, never);
        assert_eq!(refused, Err(approval_outdated()));

        let row = |mine| RowOfPlan {
            rows: vec![mark('c'), mark('d')],
            mine,
        };
        let of_series = json!({ "mark": mark('a'), "at": "2026-03-02" });
        let in_plan = start(alone('e'), Some(row(of_series.clone())));
        let asked = in_plan.check_yes(&now, |approval, rows, mine| {
            *approval == in_plan.approval && rows.len() == 2 && *mine == of_series
        });
        assert_eq!(asked, Ok(()));
        let broken = in_plan.check_yes(&now, |_, _, _| false);
        assert_eq!(broken, Err(approval_outdated()));
        for mine in [json!({ "mark": mark('b') }), json!({}), json!("a")] {
            let other = start(alone('e'), Some(row(mine)));
            let refused = other.check_yes(&now, |_, _, _| true);
            assert_eq!(refused, Err(approval_outdated()), "a row of another record");
        }
        let too_many = SeriesAsItIs { people: 4, ..now };
        let refused = start(alone('a'), None).check_yes(&too_many, never);
        assert_eq!(
            refused,
            Err(approval_outdated()),
            "one more than anybody read"
        );
        let other_words = [sends('a', 'b'), sends('d', 'b')];
        let another = [sends('a', 'b'), sends('c', 'd')];
        for sends in [&other_words, &another] {
            let refused = start(alone('a'), None).check_yes(&SeriesAsItIs { sends, ..now }, never);
            assert_eq!(refused, Err(approval_outdated()), "{sends:?}");
        }
    }

    #[test]
    fn a_yes_to_a_mail_is_for_this_mail_and_these_people() {
        let mail = MailAsItIs {
            mark: mark('a'),
            sends: sends('a', 'b'),
        };
        let snapshot = SnapshotId(Uuid::from_u128(5));
        let now = OffsetDateTime::UNIX_EPOCH;
        let asked = |covers| LetGo {
            project: ProjectId(Uuid::nil()),
            record: record(1),
            step: StepId::parse("a1").expect("an id"),
            approval: Approval::issue(covers, mark('f'), Approver::LocalOwner, now),
            actor: Actor::LocalOwner,
        };
        assert_eq!(asked(alone('a')).check_yes(&mail, snapshot), Ok(()));
        let others = SnapshotId(Uuid::from_u128(6));
        let refused = Err(approval_outdated());
        assert_eq!(asked(alone('a')).check_yes(&mail, others), refused);
        assert_eq!(asked(alone('b')).check_yes(&mail, snapshot), refused);
        let by_another = MailAsItIs {
            sends: sends('a', 'c'),
            ..mail
        };
        assert_eq!(asked(alone('a')).check_yes(&by_another, snapshot), refused);
    }

    #[test]
    fn everybody_of_a_snapshot_starts_together() {
        let snapshot = Uuid::from_u128(5);
        let people = Some(People::Snapshot { snapshot, count: 3 });
        let covers = Covers {
            people,
            ..Covers::texts(Vec::new())
        };
        let known = start(covers, None).people();
        assert_eq!(known, Ok((SnapshotId(snapshot), 3)));
        let nobody = start(Covers::texts(Vec::new()), None).people();
        assert_eq!(nobody.expect_err("nobody").code, "wrong_people");
    }
}
