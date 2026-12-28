// SPDX-License-Identifier: Apache-2.0
//! `inbox.elsewhere@1` in memory, and the suite that the fake and the module both pass. Each case wants a bench of its own.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use async_trait::async_trait;
use ever_pinler_core::contract::{Answer, Call, Nothing};
use ever_pinler_core::id::{ContactId, WorkspaceId};
use ever_pinler_core::name::{DeclName, ModuleId, RecordKind};
use ever_pinler_core::principal::Workspace;
use ever_pinler_core::record::RecordRef;
use ever_pinler_core::transaction::Transaction;
use ever_pinler_projects_api::ProjectId;
use ever_pinler_test_utils::{
    CountedIds, FakeTransaction, TEST_NOW, Transactions, call_in, two_workspaces,
};
use time::Duration;

use crate::{ElsewhereDecl, InboxElsewhere, NoteElsewhere, ShownElsewhere, unknown_kind};

/// The records that show, with the workspace and the project of each.
type Rows = BTreeMap<(WorkspaceId, ProjectId, RecordRef), ShownElsewhere>;

/// The records of other parts without a database and without a list. A copy shares the same ones.
#[derive(Debug, Clone)]
pub struct FakeElsewhere {
    kinds: Arc<Vec<ElsewhereDecl>>,
    rows: Arc<Mutex<Rows>>,
}

impl FakeElsewhere {
    /// An inbox that knows these kinds.
    #[must_use]
    pub fn new(kinds: Vec<ElsewhereDecl>) -> Self {
        Self {
            kinds: Arc::new(kinds),
            rows: Arc::default(),
        }
    }

    /// What shows in a project, by its record.
    #[must_use]
    pub fn shown(
        &self,
        workspace: WorkspaceId,
        project: ProjectId,
    ) -> BTreeMap<RecordRef, ShownElsewhere> {
        let rows = self.rows();
        let here = rows
            .iter()
            .filter(|(key, _)| (key.0, key.1) == (workspace, project));
        here.map(|(key, shown)| (key.2.clone(), *shown)).collect()
    }

    fn rows(&self) -> MutexGuard<'_, Rows> {
        self.rows.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

#[async_trait]
impl InboxElsewhere for FakeElsewhere {
    async fn note(
        &self,
        call: &Call,
        transaction: &dyn Transaction,
        asked: NoteElsewhere,
    ) -> Answer<Nothing> {
        if !self.kinds.iter().any(|kind| kind.is_of(&asked.record)) {
            return Err(unknown_kind(&asked.record));
        }
        let key = (call.scope()?.workspace(), asked.project, asked.record);
        let mut rows = self.rows();
        let before = match asked.shows {
            Some(shown) => rows.insert(key.clone(), shown),
            None => rows.remove(&key),
        };
        let shared = self.clone();
        FakeTransaction::on_undo(transaction, move || {
            let mut rows = shared.rows();
            match before {
                Some(before) => rows.insert(key, before),
                None => rows.remove(&key),
            };
        });
        Ok(Nothing {})
    }
}

/// What the suite needs of the thing it tests. The bench knows the kinds of [`kinds`].
#[async_trait]
pub trait ElsewhereBench: Transactions {
    /// The service.
    fn elsewhere(&self) -> Arc<dyn InboxElsewhere>;

    /// Makes a project in this workspace, and the workspace when it is not there.
    async fn add_project(&self, workspace: &Workspace) -> ProjectId;

    /// Makes a person known in a project.
    async fn add_person(&self, workspace: &Workspace, project: ProjectId) -> ContactId;

    /// What shows in the inbox of a project from other parts, by its record.
    async fn shown(
        &self,
        workspace: &Workspace,
        project: ProjectId,
    ) -> BTreeMap<RecordRef, ShownElsewhere>;
}

/// The two kinds the suite uses.
#[must_use]
pub fn kinds() -> Vec<ElsewhereDecl> {
    let table = [
        (
            DeclName::from_static("mentions.letter"),
            "Letter from Mentions",
        ),
        (DeclName::from_static("submissions.entry"), "Submission"),
    ];
    let kinds = table.into_iter().map(|(name, words)| ElsewhereDecl {
        name,
        words: words.to_owned(),
    });
    kinds.collect()
}

fn record(module: &'static str, kind: &'static str, number: u64) -> RecordRef {
    let (module, kind) = (ModuleId::from_static(module), RecordKind::from_static(kind));
    RecordRef::new(module, kind, CountedIds::nth(0x3EC_0000 + number))
}

fn letter(number: u64) -> RecordRef {
    record("mentions", "letter", number)
}

/// It waits, since this many minutes after the test began.
fn waits(minutes: i64) -> ShownElsewhere {
    ShownElsewhere {
        contact: None,
        waits: true,
        at: TEST_NOW + Duration::minutes(minutes),
    }
}

/// A project of a workspace, and somebody who notes something there.
struct Desk<'a, B> {
    bench: &'a B,
    workspace: Workspace,
    project: ProjectId,
    call: Call,
}

impl<'a, B: ElsewhereBench> Desk<'a, B> {
    fn at(bench: &'a B, workspace: &Workspace, project: ProjectId) -> Self {
        Self {
            bench,
            workspace: workspace.clone(),
            project,
            call: call_in(workspace),
        }
    }

    async fn new(bench: &'a B) -> Self {
        let [acme, _] = two_workspaces();
        let project = bench.add_project(&acme).await;
        Self::at(bench, &acme, project)
    }

    fn says(&self, record: RecordRef, shows: Option<ShownElsewhere>) -> NoteElsewhere {
        NoteElsewhere {
            project: self.project,
            record,
            shows,
        }
    }

    async fn note(&self, record: RecordRef, shows: Option<ShownElsewhere>) {
        let transaction = self.bench.begin(self.workspace.id).await;
        let service = self.bench.elsewhere();
        let asked = self.says(record, shows);
        let noted = service.note(&self.call, &transaction, asked).await;
        noted.expect("an answer");
        self.bench.keep(transaction).await;
    }

    async fn shown(&self) -> Vec<(RecordRef, ShownElsewhere)> {
        let shown = self.bench.shown(&self.workspace, self.project).await;
        shown.into_iter().collect()
    }
}

/// A record shows as its part said last, until the part says that it does not show any more.
pub async fn showing(bench: &impl ElsewhereBench) {
    let desk = Desk::new(bench).await;
    assert_eq!(desk.shown().await, [], "nothing yet");
    desk.note(letter(1), Some(waits(1))).await;
    desk.note(letter(1), Some(waits(1))).await;
    assert_eq!(desk.shown().await, [(letter(1), waits(1))], "once");
    let ada = bench.add_person(&desk.workspace, desk.project).await;
    let read = ShownElsewhere {
        contact: Some(ada),
        waits: false,
        ..waits(2)
    };
    desk.note(letter(1), Some(read)).await;
    let entry = record("submissions", "entry", 1);
    desk.note(entry.clone(), Some(waits(3))).await;
    let expected = [(letter(1), read), (entry.clone(), waits(3))];
    assert_eq!(desk.shown().await, expected);
    desk.note(entry.clone(), Some(waits(2))).await;
    let expected = [(letter(1), read), (entry.clone(), waits(2))];
    let told = "the last call counts, not the latest time";
    assert_eq!(desk.shown().await, expected, "{told}");
    desk.note(letter(1), None).await;
    desk.note(letter(1), None).await;
    desk.note(letter(2), None).await;
    assert_eq!(desk.shown().await, [(entry.clone(), waits(2))]);
    desk.note(letter(1), Some(waits(0))).await;
    desk.note(entry, None).await;
    assert_eq!(desk.shown().await, [(letter(1), waits(0))], "back again");
}

/// Nothing stays of a call whose transaction is undone, and a kind nobody declares is a mistake.
pub async fn undoing(bench: &impl ElsewhereBench) {
    let desk = Desk::new(bench).await;
    desk.note(letter(1), Some(waits(1))).await;
    let service = bench.elsewhere();
    let transaction = bench.begin(desk.workspace.id).await;
    let changes = [
        (letter(1), Some(waits(2))),
        (letter(1), None),
        (letter(2), Some(waits(3))),
    ];
    for (record, shows) in changes {
        let asked = desk.says(record, shows);
        let noted = service.note(&desk.call, &transaction, asked).await;
        noted.expect("an answer");
    }
    bench.undo(transaction).await;
    assert_eq!(desk.shown().await, [(letter(1), waits(1))]);

    for strange in [record("mentions", "page", 1), record("emails", "letter", 1)] {
        let transaction = bench.begin(desk.workspace.id).await;
        let asked = desk.says(strange, Some(waits(1)));
        let mistake = service.note(&desk.call, &transaction, asked).await;
        bench.undo(transaction).await;
        assert_eq!(mistake.expect_err("a mistake").code, "unknown_kind");
    }
    assert_eq!(desk.shown().await, [(letter(1), waits(1))]);
}

/// Another project and another workspace neither see a record nor change it.
pub async fn keeping_apart(bench: &impl ElsewhereBench) {
    let desk = Desk::new(bench).await;
    let [acme, birch] = two_workspaces();
    let other = Desk::at(bench, &acme, bench.add_project(&acme).await);
    let theirs = Desk::at(bench, &birch, bench.add_project(&birch).await);
    desk.note(letter(1), Some(waits(1))).await;
    for place in [&other, &theirs] {
        assert_eq!(place.shown().await, [], "it is not theirs");
        place.note(letter(1), None).await;
        place.note(letter(2), Some(waits(2))).await;
        assert_eq!(place.shown().await, [(letter(2), waits(2))]);
    }
    assert_eq!(desk.shown().await, [(letter(1), waits(1))]);
    other.note(letter(1), Some(waits(4))).await;
    assert_eq!(desk.shown().await, [(letter(1), waits(1))], "still its own");
    let both = [(letter(1), waits(4)), (letter(2), waits(2))];
    assert_eq!(other.shown().await, both, "one row in each project");
}
