// SPDX-License-Identifier: Apache-2.0
//! What every implementation of `automation.enrol@1` holds to. The module and the fake run the same suite:
//!
//! ```ignore
//! #[tokio::test]
//! async fn somebody_comes_in_once() {
//!     conformance::entering(&ModuleBench::new().await).await;
//! }
//! ```
//!
//! Each function wants a bench of its own.

use std::sync::Arc;

use async_trait::async_trait;
use ever_pinler_core::actor::Actor;
use ever_pinler_core::contract::{Answer, Call, CallError};
use ever_pinler_core::id::ContactId;
use ever_pinler_core::principal::Workspace;
use ever_pinler_core::problem::Problem;
use ever_pinler_people_api::person_not_found;
use ever_pinler_projects_api::ProjectId;
use ever_pinler_test_utils::{Transactions, call_in, two_workspaces};
use uuid::Uuid;

use super::{MadeUp, MailStands, Told};
use crate::{
    AutomationEnrol, AutomationId, Enrol, EnrolmentId, KEY_LENGTH, Leave, LeaveFrom, LeaveReason,
    Left, Stands, automation_not_found, not_running,
};

mod ends;

pub use ends::{
    leaving_an_audience, merging, merging_what_is_sent, merging_who_left, taking_mails_back,
    telling, two_at_once,
};

/// Many places, and nobody comes in twice.
const ONCE: MadeUp = MadeUp {
    places: 100,
    again: false,
    writes_to: None,
};

/// What a suite needs of the thing it tests: its service, and what stands around it.
#[async_trait]
pub trait Bench: Transactions {
    /// The service under test.
    fn enrol(&self) -> Arc<dyn AutomationEnrol>;

    /// Makes a project in this workspace, and the workspace when it is not there.
    async fn add_project(&self, workspace: &Workspace) -> ProjectId;

    /// Somebody the project knows.
    async fn add_person(&self, workspace: &Workspace, project: ProjectId) -> ContactId;

    /// An automation that is on and has one long wait, so that whoever comes in stays there.
    async fn add_automation(
        &self,
        workspace: &Workspace,
        project: ProjectId,
        made_up: MadeUp,
    ) -> AutomationId;

    /// Two people of the project turn out to be one, and `stays` is the id they keep. It is over when the module has heard of
    /// it and done what follows.
    async fn merge(
        &self,
        workspace: &Workspace,
        project: ProjectId,
        goes: ContactId,
        stays: ContactId,
    );

    /// This stay reaches the end of its automation.
    async fn finish(&self, workspace: &Workspace, stay: EnrolmentId);

    /// Queues a mail of this stay. It does not go out by itself, or the mail service has it and nobody heard yet what became
    /// of it.
    async fn add_mail(&self, workspace: &Workspace, stay: EnrolmentId, stands: MailStands);

    /// How many mails to this person wait for their turn, whichever stay they are of.
    async fn waiting_mails(&self, workspace: &Workspace, contact: ContactId) -> usize;

    /// Every [`EnrolmentStarted`](crate::EnrolmentStarted) and [`EnrolmentLeft`](crate::EnrolmentLeft) of this workspace, in the
    /// order they were sent.
    async fn told(&self, workspace: &Workspace) -> Vec<Told>;

    /// Switches an automation off.
    async fn switch_off(&self, workspace: &Workspace, automation: AutomationId);
}

/// Somebody who asks, and the project they ask from.
struct Desk<'a, B> {
    bench: &'a B,
    service: Arc<dyn AutomationEnrol>,
    workspace: Workspace,
    project: ProjectId,
    call: Call,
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
            service: bench.enrol(),
            call: call_in(&workspace),
            workspace,
            project,
        }
    }

    async fn person(&self) -> ContactId {
        self.bench.add_person(&self.workspace, self.project).await
    }

    async fn automation(&self, made_up: MadeUp) -> AutomationId {
        let bench = self.bench;
        bench
            .add_automation(&self.workspace, self.project, made_up)
            .await
    }

    fn wants(&self, key: &str, automation: AutomationId, contact: ContactId) -> Enrol {
        Enrol {
            key: key.to_owned(),
            project: self.project,
            automation,
            contact,
            actor: Actor::LocalOwner,
        }
    }

    async fn ask(&self, asked: Enrol) -> Answer<Result<Stands, Problem>> {
        let transaction = self.bench.begin(self.workspace.id).await;
        let stands = self.service.enrol(&self.call, &transaction, asked).await;
        self.bench.keep(transaction).await;
        stands
    }

    async fn enrol(&self, key: &str, automation: AutomationId, contact: ContactId) -> Stands {
        let stands = self.ask(self.wants(key, automation, contact)).await;
        stands.expect("an answer").expect("a place")
    }

    /// The id of a new stay.
    async fn comes_in(
        &self,
        key: &str,
        automation: AutomationId,
        contact: ContactId,
    ) -> EnrolmentId {
        match self.enrol(key, automation, contact).await {
            Stands::In(id) => id,
            other => unreachable!("{key} came in, and stands {other:?}"),
        }
    }

    fn goes(&self, contact: ContactId, from: LeaveFrom) -> Leave {
        Leave {
            project: self.project,
            contact,
            from,
            reason: LeaveReason::ByHand,
            actor: Actor::LocalOwner,
        }
    }

    /// How many stays end when somebody takes them out.
    async fn leave(&self, contact: ContactId, from: LeaveFrom) -> Result<u32, Problem> {
        let left = self.leaves(self.goes(contact, from)).await;
        left.map(|left| left.ended)
    }

    async fn leaves(&self, asked: Leave) -> Result<Left, Problem> {
        let transaction = self.bench.begin(self.workspace.id).await;
        let left = self.service.leave(&self.call, &transaction, asked).await;
        self.bench.keep(transaction).await;
        left.expect("an answer")
    }
}

/// Somebody comes in once. The same key is the same stay, and another key finds them inside.
pub async fn entering(bench: &impl Bench) {
    let desk = Desk::new(bench).await;
    let (welcome, news) = (desk.automation(ONCE).await, desk.automation(ONCE).await);
    let (ines, tom) = (desk.person().await, desk.person().await);
    let stay = desk.comes_in("import:1", welcome, ines).await;
    let again = desk.enrol("import:1", welcome, ines).await;
    assert_eq!(again, Stands::In(stay), "the same key once more");
    let twice = desk.enrol("import:2", welcome, ines).await;
    assert_eq!(twice, Stands::InsideAlready(stay));
    let other = desk.comes_in("import:3", welcome, tom).await;
    assert_ne!(other, stay, "each has a stay of their own");
    let there = desk.comes_in("import:4", news, ines).await;
    assert_ne!(there, stay, "one can be in two automations");
    for (automation, contact) in [(welcome, tom), (news, ines)] {
        let mistake = desk.ask(desk.wants("import:1", automation, contact)).await;
        assert_eq!(mistake.map_err(code), Err("key_in_use".to_owned()));
    }
    assert_eq!(desk.leave(ines, LeaveFrom::Everything).await, Ok(2));
    let again = desk.enrol("import:1", welcome, ines).await;
    assert_eq!(again, Stands::In(stay), "a key is one stay for good");
    assert_eq!(
        desk.leave(ines, LeaveFrom::Everything).await,
        Ok(0),
        "and nobody came in"
    );
}

fn code(mistake: CallError) -> String {
    mistake.code.into_owned()
}

/// Nothing stays of a call whose transaction is undone.
pub async fn undoing(bench: &impl Bench) {
    let desk = Desk::new(bench).await;
    let welcome = desk.automation(ONCE).await;
    let ines = desk.person().await;
    let transaction = bench.begin(desk.workspace.id).await;
    let asked = desk.wants("import:1", welcome, ines);
    let stands = desk.service.enrol(&desk.call, &transaction, asked).await;
    stands.expect("an answer").expect("a place");
    bench.undo(transaction).await;
    assert_eq!(
        desk.leave(ines, LeaveFrom::Everything).await,
        Ok(0),
        "nobody came in"
    );

    let stay = desk.comes_in("import:2", welcome, ines).await;
    let transaction = bench.begin(desk.workspace.id).await;
    let asked = desk.goes(ines, LeaveFrom::Automation(welcome));
    let left = desk.service.leave(&desk.call, &transaction, asked).await;
    let one = Left {
        ended: 1,
        ..Left::default()
    };
    assert_eq!(left, Ok(Ok(one)));
    bench.undo(transaction).await;
    let still = desk.enrol("import:3", welcome, ines).await;
    assert_eq!(still, Stands::InsideAlready(stay), "nobody left");
}

/// When every place is taken the next ones wait in line, and they can leave from there.
pub async fn waiting_in_line(bench: &impl Bench) {
    let desk = Desk::new(bench).await;
    let small = MadeUp { places: 1, ..ONCE };
    let welcome = desk.automation(small).await;
    let (ines, tom) = (desk.person().await, desk.person().await);
    desk.comes_in("import:1", welcome, ines).await;
    let waits = desk.enrol("import:2", welcome, tom).await;
    let Stands::InLine(stay) = waits else {
        unreachable!("the place is taken, and Tom stands {waits:?}");
    };
    let again = desk.enrol("import:2", welcome, tom).await;
    assert_eq!(again, Stands::InLine(stay), "the same key once more");
    let twice = desk.enrol("import:3", welcome, tom).await;
    assert_eq!(twice, Stands::InsideAlready(stay));
    assert_eq!(desk.leave(tom, LeaveFrom::Automation(welcome)).await, Ok(1));
}

/// Somebody leaves one automation or all of the project, and leaving twice is no mistake.
pub async fn leaving(bench: &impl Bench) {
    let desk = Desk::new(bench).await;
    let (ines, tom) = (desk.person().await, desk.person().await);
    let (welcome, news) = (desk.automation(ONCE).await, desk.automation(ONCE).await);
    let third = desk.automation(ONCE).await;
    for (count, automation) in [welcome, news, third].into_iter().enumerate() {
        let key = |who: &str| format!("import:{who}:{count}");
        desk.comes_in(&key("ines"), automation, ines).await;
        desk.comes_in(&key("tom"), automation, tom).await;
    }
    assert_eq!(
        desk.leave(ines, LeaveFrom::Automation(welcome)).await,
        Ok(1)
    );
    assert_eq!(
        desk.leave(ines, LeaveFrom::Automation(welcome)).await,
        Ok(0),
        "once is all"
    );
    assert_eq!(
        desk.leave(ines, LeaveFrom::Everything).await,
        Ok(2),
        "the other two"
    );
    assert_eq!(desk.leave(ines, LeaveFrom::Everything).await, Ok(0));
    assert_eq!(
        desk.leave(tom, LeaveFrom::Everything).await,
        Ok(3),
        "Tom was still inside"
    );
}

/// Whether somebody comes in again is for the automation to say.
pub async fn coming_back(bench: &impl Bench) {
    let desk = Desk::new(bench).await;
    let ines = desk.person().await;
    let once = desk.automation(ONCE).await;
    desk.comes_in("import:1", once, ines).await;
    assert_eq!(desk.leave(ines, LeaveFrom::Automation(once)).await, Ok(1));
    let stands = desk.enrol("import:2", once, ines).await;
    let Stands::NotIn { code, why } = stands else {
        unreachable!("she was in it, and stands {stands:?}");
    };
    assert!(!code.is_empty() && !why.is_empty(), "it says why");
    assert_eq!(desk.leave(ines, LeaveFrom::Everything).await, Ok(0));

    let often = desk
        .automation(MadeUp {
            again: true,
            ..ONCE
        })
        .await;
    let first = desk.comes_in("import:3", often, ines).await;
    assert_eq!(desk.leave(ines, LeaveFrom::Automation(often)).await, Ok(1));
    let second = desk.comes_in("import:4", often, ines).await;
    assert_ne!(second, first, "a stay of its own");
}

/// Another project and another workspace find neither the automation nor the people in it.
pub async fn keeping_apart(bench: &impl Bench) {
    let desk = Desk::new(bench).await;
    let welcome = desk.automation(ONCE).await;
    let ines = desk.person().await;
    let stay = desk.comes_in("import:1", welcome, ines).await;
    let [acme, birch] = two_workspaces();
    let other = bench.add_project(&acme).await;
    let theirs = bench.add_project(&birch).await;
    let places = [
        Desk::at(bench, acme, other),
        Desk::at(bench, birch.clone(), theirs),
        Desk::at(bench, birch, desk.project),
    ];
    for place in &places {
        for contact in [ines, place.person().await] {
            let refused = place.ask(place.wants("import:2", welcome, contact)).await;
            assert_eq!(refused, Ok(Err(automation_not_found())));
        }
        let refused = place.leave(ines, LeaveFrom::Automation(welcome)).await;
        assert_eq!(refused, Err(automation_not_found()));
        assert_eq!(
            place.leave(ines, LeaveFrom::Everything).await,
            Ok(0),
            "nobody they know"
        );
    }
    let [in_other, in_theirs, _] = &places;
    for place in [in_other, in_theirs] {
        let own = place.automation(ONCE).await;
        let refused = place.ask(place.wants("import:3", own, ines)).await;
        assert_eq!(refused, Ok(Err(person_not_found())), "of another project");
    }
    let own = in_theirs.automation(ONCE).await;
    let same_key = in_theirs.person().await;
    in_theirs.comes_in("import:1", own, same_key).await;
    let still = desk.enrol("import:4", welcome, ines).await;
    assert_eq!(still, Stands::InsideAlready(stay));
}

/// An automation that is off lets nobody in and lets everybody out. What is wrong is said before anything happens.
pub async fn refusing(bench: &impl Bench) {
    let desk = Desk::new(bench).await;
    let welcome = desk.automation(ONCE).await;
    let (ines, tom) = (desk.person().await, desk.person().await);
    desk.comes_in("import:1", welcome, ines).await;
    let nobody = ContactId(Uuid::nil());
    let refused = desk.ask(desk.wants("import:2", welcome, nobody)).await;
    assert_eq!(refused, Ok(Err(person_not_found())));
    let unknown = AutomationId(Uuid::nil());
    let refused = desk.ask(desk.wants("import:2", unknown, tom)).await;
    assert_eq!(refused, Ok(Err(automation_not_found())));
    let refused = desk.leave(ines, LeaveFrom::Automation(unknown)).await;
    assert_eq!(refused, Err(automation_not_found()));
    for key in [String::new(), "k".repeat(KEY_LENGTH + 1)] {
        let mistake = desk.ask(desk.wants(&key, welcome, tom)).await;
        assert_eq!(mistake.map_err(code), Err("wrong_key".to_owned()));
    }
    bench.switch_off(&desk.workspace, welcome).await;
    let refused = desk.ask(desk.wants("import:2", welcome, tom)).await;
    assert_eq!(refused, Ok(Err(not_running())));
    assert_eq!(
        desk.leave(tom, LeaveFrom::Everything).await,
        Ok(0),
        "nobody came in"
    );
    assert_eq!(
        desk.leave(ines, LeaveFrom::Automation(welcome)).await,
        Ok(1),
        "she may go"
    );
}
