// SPDX-License-Identifier: Apache-2.0
//! What every implementation of this contract holds to. The module and the fake run the same suite:
//!
//! ```ignore
//! #[tokio::test]
//! async fn a_record_has_one_row() {
//!     conformance::opening(&ModuleBench::new().await).await;
//! }
//! ```
//!
//! Each function wants a bench of its own, without any row, in a build that declares [`forms`](super::forms).

use std::collections::BTreeMap;
use std::sync::Arc;

use async_trait::async_trait;
use ever_pinler_core::actor::Actor;
use ever_pinler_core::contract::Call;
use ever_pinler_core::id::ContactId;
use ever_pinler_core::name::{ModuleId, TurnKind};
use ever_pinler_core::principal::Workspace;
use ever_pinler_projects_api::ProjectId;
use ever_pinler_test_utils::{CountedIds, TEST_NOW, Transactions, call_in, two_workspaces};
use time::{Duration, OffsetDateTime};

use super::{ADVICE, DUE, NEEDS_ANSWER, STOPPED, TO_DO, note, open_about};
use crate::{
    AskWaiting, CloseTurn, HowClosed, MAX_WAITING, OpenTurn, Turn, TurnClosed, TurnId, TurnsList,
    VALUE_LENGTH,
};

/// What a suite needs of the thing it tests: its service, and what stands around it.
#[async_trait]
pub trait Bench: Transactions {
    /// The service under test.
    fn turns(&self) -> Arc<dyn TurnsList>;

    /// Makes a project in this workspace, and the workspace when it is not there.
    async fn add_project(&self, workspace: &Workspace) -> ProjectId;

    /// Somebody who holds [`DECIDE`](super::DECIDE) in every workspace.
    fn decides(&self) -> Actor;

    /// Somebody who is there and does not hold it.
    fn only_looks(&self) -> Actor;

    /// Puts a row off, as a person does it on the page.
    async fn put_off(&self, workspace: &Workspace, row: TurnId, until: OffsetDateTime);

    /// Erases somebody who had these ids, in one project or everywhere: the data plan of the module does it.
    async fn erase_person(
        &self,
        workspace: &Workspace,
        ids: &[ContactId],
        project: Option<ProjectId>,
    );

    /// The events [`TurnClosed`] the service sent for this workspace, the oldest first.
    async fn closed(&self, workspace: &Workspace) -> Vec<TurnClosed>;
}

/// A project of Acme, with what the steps below need.
struct Desk<'a, B> {
    bench: &'a B,
    turns: Arc<dyn TurnsList>,
    acme: Workspace,
    birch: Workspace,
    project: ProjectId,
    call: Call,
}

impl<'a, B: Bench> Desk<'a, B> {
    async fn new(bench: &'a B) -> Self {
        let [acme, birch] = two_workspaces();
        let project = bench.add_project(&acme).await;
        Self {
            bench,
            turns: bench.turns(),
            call: call_in(&acme),
            acme,
            birch,
            project,
        }
    }

    async fn open(&self, open: OpenTurn) -> Turn {
        let transaction = self.bench.begin(self.acme.id).await;
        let opened = self.turns.open(&self.call, &transaction, open).await;
        self.bench.keep(transaction).await;
        opened.expect("an answer").expect("a row")
    }

    async fn close(&self, kind: &TurnKind, count: u64, how: HowClosed) {
        let transaction = self.bench.begin(self.acme.id).await;
        let close = CloseTurn {
            kind: kind.clone(),
            record: note(count),
            how,
            actor: self.bench.decides(),
        };
        let closed = self.turns.close(&self.call, &transaction, close).await;
        closed.expect("an answer");
        self.bench.keep(transaction).await;
    }

    async fn waiting_in(&self, workspace: &Workspace, project: ProjectId, who: Actor) -> Vec<Turn> {
        let ask = AskWaiting {
            project,
            who,
            limit: MAX_WAITING,
        };
        let answer = self.turns.waiting(&call_in(workspace), ask).await;
        answer.expect("an answer")
    }

    /// What waits in the project, as somebody sees it who may decide.
    async fn waiting(&self) -> Vec<Turn> {
        self.waiting_in(&self.acme, self.project, self.bench.decides())
            .await
    }

    fn about(&self, kind: &TurnKind, count: u64) -> OpenTurn {
        open_about(kind, self.project, count)
    }
}

/// The same row with another name in its sentence.
fn renamed(mut open: OpenTurn) -> OpenTurn {
    open.values
        .insert("name".to_owned(), "Another name".to_owned());
    open
}

/// One record has one row of a kind, which a second call brings up to date, and only its own project sees it.
pub async fn opening(bench: &impl Bench) {
    let desk = Desk::new(bench).await;
    let first = desk.open(desk.about(&NEEDS_ANSWER, 1)).await;
    assert_eq!(first.sentence, "Note 1 asks: How much is it?");
    assert_eq!(first.address, format!("/notes/{}", note(1).id));
    assert_eq!(
        (first.button.as_str(), first.closed.as_ref()),
        ("Open", None)
    );

    let due = TEST_NOW + Duration::DAY;
    let changed = OpenTurn {
        due_at: Some(due),
        ..renamed(desk.about(&NEEDS_ANSWER, 1))
    };
    let second = desk.open(changed).await;
    assert_eq!(
        (second.id, second.opened_at),
        (first.id, first.opened_at),
        "the same row"
    );
    assert_eq!(second.sentence, "Another name asks: How much is it?");
    assert_eq!(second.due_at, Some(due));
    assert_eq!(desk.waiting().await, std::slice::from_ref(&second));

    let other_kind = desk.open(desk.about(&ADVICE, 1)).await;
    assert_ne!(other_kind.id, second.id, "another kind is another row");

    let other = bench.add_project(&desk.acme).await;
    let elsewhere = desk.open(open_about(&ADVICE, other, 2)).await;
    let decides = bench.decides();
    let seen = desk.waiting_in(&desk.acme, other, decides.clone()).await;
    assert_eq!(seen, [elsewhere]);
    assert_eq!(desk.waiting().await, [second, other_kind]);
    let from_birch = desk.waiting_in(&desk.birch, desk.project, decides).await;
    assert_eq!(from_birch, [], "a project of another workspace has no row");
}

/// What the caller undoes did not happen, and a call that is repeated changes nothing more.
pub async fn undoing(bench: &impl Bench) {
    let desk = Desk::new(bench).await;
    let transaction = bench.begin(desk.acme.id).await;
    let open = desk.about(&TO_DO, 1);
    let opened = desk
        .turns
        .open(&desk.call, &transaction, open.clone())
        .await;
    opened.expect("an answer").expect("a row");
    bench.undo(transaction).await;
    assert_eq!(
        desk.waiting().await,
        [],
        "the row went with the transaction"
    );

    let kept = desk.open(open.clone()).await;
    assert_eq!(desk.open(open).await, kept, "asked again");
    let transaction = bench.begin(desk.acme.id).await;
    let close = CloseTurn {
        kind: TO_DO,
        record: note(1),
        how: HowClosed::Done,
        actor: bench.decides(),
    };
    let closed = desk.turns.close(&desk.call, &transaction, close).await;
    closed.expect("an answer");
    bench.undo(transaction).await;
    assert_eq!(desk.waiting().await, [kept], "it still waits");
}

/// Wrong values are refused. A kind nobody declared is a mistake of the caller, and so is a name of nobody.
pub async fn refusing(bench: &impl Bench) {
    let desk = Desk::new(bench).await;
    let transaction = bench.begin(desk.acme.id).await;
    let mut open = desk.about(&ADVICE, 1);
    open.values = BTreeMap::from([("name".to_owned(), "x".repeat(VALUE_LENGTH + 1))]);
    let refused = desk.turns.open(&desk.call, &transaction, open).await;
    let problem = refused.expect("an answer").expect_err("too long");
    assert_eq!((problem.status, &*problem.code), (400, "validation_failed"));
    assert_eq!(problem.message, "Check the row.");
    assert_eq!(problem.errors[0].message, "must be at most 120 characters");

    let nobody = TurnKind::from_static("notes.nobody-declared");
    let open = OpenTurn {
        kind: nobody.clone(),
        ..desk.about(&ADVICE, 1)
    };
    let error = desk.turns.open(&desk.call, &transaction, open).await;
    assert_eq!(error.expect_err("a mistake").code, "unknown_kind");
    let open = OpenTurn {
        contact: None,
        ..desk.about(&NEEDS_ANSWER, 1)
    };
    let error = desk.turns.open(&desk.call, &transaction, open).await;
    assert_eq!(error.expect_err("whom it names").code, "no_contact");
    let close = CloseTurn {
        kind: nobody,
        record: note(1),
        how: HowClosed::Done,
        actor: Actor::Module(ModuleId::from_static("notes")),
    };
    let error = desk.turns.close(&desk.call, &transaction, close).await;
    assert_eq!(error.expect_err("a mistake").code, "unknown_kind");
    bench.undo(transaction).await;
    assert_eq!(desk.waiting().await, []);
}

/// A row that ended is gone for everybody and says so once. Closing one that is not there is fine.
pub async fn closing(bench: &impl Bench) {
    let desk = Desk::new(bench).await;
    desk.close(&ADVICE, 9, HowClosed::Gone).await;
    assert_eq!(bench.closed(&desk.acme).await, [], "nothing was there");

    let row = desk.open(desk.about(&ADVICE, 1)).await;
    desk.close(&ADVICE, 1, HowClosed::Done).await;
    desk.close(&ADVICE, 1, HowClosed::Done).await;
    assert_eq!(desk.waiting().await, []);
    let expected = TurnClosed {
        turn_id: row.id,
        project_id: desk.project,
        kind: ADVICE,
        record: note(1),
        how: HowClosed::Done,
    };
    assert_eq!(bench.closed(&desk.acme).await, [expected], "told once");

    let again = desk.open(desk.about(&ADVICE, 1)).await;
    assert_eq!(again.closed, None, "the record waits again");
    assert_eq!(desk.waiting().await, [again]);
}

/// A row a person put away stays away while it says the same, and comes back when it says something else.
pub async fn putting_away(bench: &impl Bench) {
    let desk = Desk::new(bench).await;
    let open = desk.about(&ADVICE, 1);
    desk.open(open.clone()).await;
    desk.close(&ADVICE, 1, HowClosed::NotNeeded).await;
    let same = desk.open(open.clone()).await;
    let how = same.closed.map(|closed| closed.how);
    assert_eq!(how, Some(HowClosed::NotNeeded), "the same values");
    assert_eq!(desk.waiting().await, []);
    let changed = desk.open(renamed(open.clone())).await;
    assert_eq!(changed.closed, None, "changed values");
    assert_eq!(desk.waiting().await, [changed]);

    desk.close(&ADVICE, 1, HowClosed::NotNeeded).await;
    desk.close(&ADVICE, 1, HowClosed::Gone).await;
    let next = desk.open(renamed(open)).await;
    assert_eq!(next.closed, None, "its reason ended and began again");
    let told = bench.closed(&desk.acme).await;
    let told: Vec<HowClosed> = told.into_iter().map(|event| event.how).collect();
    assert_eq!(told, [HowClosed::NotNeeded, HowClosed::NotNeeded]);
}

/// A row that was put off is not shown until its time, or until it says something else.
pub async fn putting_off(bench: &impl Bench) {
    let desk = Desk::new(bench).await;
    let open = desk.about(&ADVICE, 1);
    let row = desk.open(open.clone()).await;
    bench
        .put_off(&desk.acme, row.id, TEST_NOW + Duration::DAY)
        .await;
    assert_eq!(desk.waiting().await, []);
    let same = desk.open(open.clone()).await;
    assert!(same.put_off_until.is_some(), "the same values");
    assert_eq!(desk.waiting().await, []);
    let changed = desk.open(renamed(open)).await;
    assert_eq!(changed.put_off_until, None, "changed values");
    assert_eq!(desk.waiting().await, std::slice::from_ref(&changed));
    bench
        .put_off(&desk.acme, row.id, TEST_NOW - Duration::MINUTE)
        .await;
    assert_eq!(desk.waiting().await.len(), 1, "its time has come");
}

/// The five groups in their order. Within one, what has a time comes first, the earliest before the others, and then
/// what waits longest.
pub async fn ordering(bench: &impl Bench) {
    let desk = Desk::new(bench).await;
    let kinds = [ADVICE, TO_DO, STOPPED, DUE, NEEDS_ANSWER];
    let times = [None, None, Some(2), Some(1)];
    let mut count = 0;
    for kind in &kinds {
        for days in times {
            count += 1;
            let open = OpenTurn {
                due_at: days.map(|days| TEST_NOW + Duration::days(days)),
                ..desk.about(kind, count)
            };
            desk.open(open).await;
        }
    }
    let seen = desk.waiting().await;
    let seen: Vec<_> = seen.iter().map(|turn| turn.record.clone()).collect();
    let mut expected = Vec::new();
    for group in (0..5).rev() {
        expected.extend([4, 3, 1, 2].map(|place| note(group * 4 + place)));
    }
    assert_eq!(seen, expected);
    limits(&desk, &expected[0]).await;
}

async fn limits<B: Bench>(desk: &Desk<'_, B>, first: &ever_pinler_core::record::RecordRef) {
    let ask = |limit| AskWaiting {
        project: desk.project,
        who: desk.bench.decides(),
        limit,
    };
    let one = desk.turns.waiting(&desk.call, ask(1)).await;
    let one = one.expect("an answer");
    assert_eq!((one.len(), &one[0].record), (1, first));
    for limit in [0, MAX_WAITING + 1] {
        let refused = desk.turns.waiting(&desk.call, ask(limit)).await;
        assert_eq!(refused.expect_err("refused").code, "out_of_range");
    }
}

/// Only who may decide a row sees it, whomever it is meant for.
pub async fn deciding(bench: &impl Bench) {
    let desk = Desk::new(bench).await;
    let decides = bench.decides();
    let open = OpenTurn {
        for_whom: bench.only_looks().person(),
        ..desk.about(&ADVICE, 1)
    };
    let row = desk.open(open).await;
    assert_eq!(desk.waiting().await, [row]);
    let seen = desk
        .waiting_in(&desk.acme, desk.project, bench.only_looks())
        .await;
    assert_eq!(seen, [], "a viewer decides nothing");
    assert_ne!(decides, bench.only_looks());
}

/// Whoever is erased takes the rows about them along, waiting or closed, and nobody is told. Other rows stay.
pub async fn erasing(bench: &impl Bench) {
    let desk = Desk::new(bench).await;
    let other = bench.add_project(&desk.acme).await;
    let [ines, was_ines, tom] = [1, 2, 3].map(|one| ContactId(CountedIds::nth(0xC0_0000 + one)));
    let about = |project, contact, count| OpenTurn {
        contact,
        ..open_about(&ADVICE, project, count)
    };
    let row = desk.open(about(desk.project, Some(ines), 1)).await;
    assert_eq!(row.contact, Some(ines));
    desk.open(about(desk.project, Some(was_ines), 2)).await;
    desk.close(&ADVICE, 2, HowClosed::NotNeeded).await;
    let of_tom = desk.open(about(desk.project, Some(tom), 3)).await;
    let of_nobody = desk.open(about(desk.project, None, 4)).await;
    let elsewhere = desk.open(about(other, Some(ines), 5)).await;
    let told = bench.closed(&desk.acme).await;

    let ids = [ines, was_ines];
    bench.erase_person(&desk.birch, &ids, None).await;
    assert_eq!(desk.waiting().await.len(), 3, "another workspace");
    let here = Some(desk.project);
    bench.erase_person(&desk.acme, &ids, here).await;
    let stays = [of_tom, of_nobody];
    assert_eq!(desk.waiting().await, stays, "the rows about others stay");
    let seen = |project| desk.waiting_in(&desk.acme, project, bench.decides());
    assert_eq!(seen(other).await, [elsewhere], "another project");
    let again = desk.open(about(desk.project, None, 2)).await;
    assert_eq!(again.closed, None, "nothing is left of the closed one");
    desk.close(&ADVICE, 2, HowClosed::Gone).await;

    bench.erase_person(&desk.acme, &ids, None).await;
    assert_eq!(seen(other).await, [], "everywhere");
    assert_eq!(desk.waiting().await, stays);
    let told_now = bench.closed(&desk.acme).await;
    assert_eq!(told_now.len(), told.len() + 1, "an erase tells nobody");
}
