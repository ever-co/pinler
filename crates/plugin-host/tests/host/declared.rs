// SPDX-License-Identifier: Apache-2.0
//! What a module declares for others: its work that goes on by itself, its records as cards, what it makes out of the
//! records of another one, and which of its own use them. Whoever shows them gets the answers of all modules, also when one
//! of them fails.

use std::ops::Range;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use ever_pinler_auth::{Grants, Permits};
use ever_pinler_core::access::{AccessRule, PermissionDecl};
use ever_pinler_core::async_trait;
use ever_pinler_core::id::{PersonId, WorkspaceId};
use ever_pinler_core::name::{
    AreaId, DeclName, ModuleId, PermissionName, RecordKind, WorkspaceName,
};
use ever_pinler_core::principal::{Caller, Person, Principal, Role, Workspace, WorkspaceKind};
use ever_pinler_core::problem::Problem;
use ever_pinler_core::record::RecordRef;
use ever_pinler_core::scope::TenantScope;
use ever_pinler_db::TenantTxn;
use ever_pinler_db::testing::TestDatabase;
use ever_pinler_http::{ApiError, ApiResult};
use ever_pinler_module_api::{
    Card, CardAnswer, CardDecl, Cards, Certainty, Dated, FoundHolders, Holder, Holds, HoldsDecl,
    InUse, MAX_CARDS, MAX_RUNNING, Module, ModuleContext, MonthCost, RunState, Running,
    RunningDecl, RunsAlone, Switch, Unavailable, UseDecl,
};
use ever_pinler_plugin_api::manifest::Manifest;
use ever_pinler_plugin_host::Registry;
use ever_pinler_projects_api::ProjectId;
use ever_pinler_test_utils::TEST_NOW;
use time::OffsetDateTime;
use uuid::Uuid;

use crate::support::{VERSION, module, start};

const WRITE: PermissionName = PermissionName::from_static("letters.write");
const LETTERS: ModuleId = ModuleId::from_static("letters");
const SILENT: ModuleId = ModuleId::from_static("silent");
const LETTER: RecordKind = RecordKind::from_static("letter");
const QUEUE: DeclName = DeclName::from_static("letters.queue");
const COUNT: DeclName = DeclName::from_static("letters.count");
const HERE: ProjectId = ProjectId(Uuid::from_u128(1));

/// The round of letters that the queue sends.
const ROUND: RecordRef = RecordRef::new(
    LETTERS,
    RecordKind::from_static("round"),
    Uuid::from_u128(9),
);
const ELSEWHERE: ProjectId = ProjectId(Uuid::from_u128(2));

/// The card of a letter. The even ones belong to this project, the odd ones to another.
fn letter(cx: &ModuleContext, id: u128) -> Card {
    Card {
        id: Uuid::from_u128(id),
        project: if id.is_multiple_of(2) {
            HERE
        } else {
            ELSEWHERE
        },
        title: format!("Letter {id}"),
        line: format!("Kept by {}", cx.module()),
        address: format!("/letters/{id}"),
        state: Some("Sent".to_owned()),
    }
}

/// There are ten letters, 0 to 9.
struct LetterCards;

#[async_trait]
impl Cards for LetterCards {
    async fn read(
        &self,
        cx: &ModuleContext,
        _: &Principal,
        _: ProjectId,
        ids: &[Uuid],
    ) -> ApiResult<Vec<Card>> {
        let known = ids.iter().map(Uuid::as_u128).filter(|id| *id < 10);
        Ok(known.map(|id| letter(cx, id)).collect())
    }

    async fn find(
        &self,
        cx: &ModuleContext,
        _: &Principal,
        _: ProjectId,
        words: &str,
        _: usize,
    ) -> ApiResult<Vec<Card>> {
        let all = (0..10).map(|id| letter(cx, id));
        Ok(all.filter(|card| card.title.contains(words)).collect())
    }
}

/// Letters with a number from here on are answered this often, and by one nobody here may see.
const OFTEN: u128 = 50;

/// Each letter answers the one before it. It also says so of a letter nobody asked about.
#[async_trait]
impl Holds for LetterCards {
    async fn read(
        &self,
        cx: &ModuleContext,
        _: &Principal,
        _: ProjectId,
        ids: &[Uuid],
        limit: usize,
    ) -> ApiResult<InUse> {
        let answer = |held: u128, by: u128| Holder {
            held: Uuid::from_u128(held),
            card: letter(cx, by),
        };
        let mut found = InUse::default();
        for id in ids {
            let held = id.as_u128();
            if held < OFTEN {
                found.holders.push(answer(held, held + 1));
                continue;
            }
            // Only every second letter is in this project.
            let answers = (held..).map(|by| answer(held, by));
            found.holders.extend(answers.take(limit));
            found.unseen.push(*id);
        }
        found.holders.push(answer(99, 100));
        found.unseen.push(Uuid::from_u128(99));
        Ok(found)
    }
}

fn line(switch: Switch, cost: MonthCost) -> Running {
    Running {
        id: Uuid::nil(),
        name: "Letters that wait".to_owned(),
        address: "/letters".to_owned(),
        state: RunState::Works,
        switch,
        next: None,
        last: None,
        cost,
        part_of: None,
    }
}

/// One queue that a person can pause.
#[derive(Default)]
struct Queue(AtomicBool);

#[async_trait]
impl RunsAlone for Queue {
    async fn list(
        &self,
        _: &ModuleContext,
        _: &Principal,
        _: ProjectId,
    ) -> ApiResult<Vec<Running>> {
        let mut queue = line(Switch::Here, MonthCost::NotMeasured);
        if self.0.load(Ordering::SeqCst) {
            queue.state = RunState::Paused;
        }
        Ok(vec![queue; MAX_RUNNING + 1])
    }

    async fn dates(
        &self,
        _: &ModuleContext,
        _: &Principal,
        _: ProjectId,
        between: Range<OffsetDateTime>,
    ) -> ApiResult<Vec<Dated>> {
        let sends = Dated {
            at: between.start,
            what: "40 letters".to_owned(),
            address: "/letters".to_owned(),
            certainty: Certainty::About,
            part_of: Some(ROUND),
        };
        Ok(vec![sends])
    }

    async fn pause(
        &self,
        _: &ModuleContext,
        _: &TenantTxn,
        _: &Principal,
        _: Uuid,
    ) -> ApiResult<()> {
        self.0.store(true, Ordering::SeqCst);
        Ok(())
    }

    async fn go_on(
        &self,
        _: &ModuleContext,
        _: &TenantTxn,
        _: &Principal,
        _: Uuid,
    ) -> ApiResult<()> {
        self.0.store(false, Ordering::SeqCst);
        Ok(())
    }
}

/// Counts the letters. Nobody pauses that, and it has no dates.
struct Count;

#[async_trait]
impl RunsAlone for Count {
    async fn list(
        &self,
        _: &ModuleContext,
        _: &Principal,
        _: ProjectId,
    ) -> ApiResult<Vec<Running>> {
        let why = "Switch Letters off to stop it.".to_owned();
        Ok(vec![line(Switch::Nowhere(why), MonthCost::Free)])
    }
}

/// Keeps letters. The kind of record it makes a letter from is in its hands.
struct Letters {
    from: RecordKind,
    queue: Arc<Queue>,
}

fn letters() -> Letters {
    Letters {
        from: LETTER,
        queue: Arc::default(),
    }
}

/// Letters that answer a record of this kind.
fn answers(of: RecordKind, holds: Arc<dyn Holds>) -> HoldsDecl {
    HoldsDecl {
        of_module: LETTERS,
        of,
        record: LETTER,
        title: "Answers".to_owned(),
        holds,
    }
}

fn may_write() -> PermissionDecl {
    PermissionDecl {
        name: WRITE,
        title: "Write letters".to_owned(),
        roles: vec![Role::Owner],
    }
}

fn runs(name: DeclName, work: Arc<dyn RunsAlone>) -> RunningDecl {
    RunningDecl {
        name,
        title: "Letters".to_owned(),
        area: AreaId::from_static("letters"),
        access: AccessRule::signed_in().needs(WRITE),
        work,
    }
}

impl Module for Letters {
    fn id(&self) -> ModuleId {
        LETTERS
    }

    fn manifest(&self) -> Manifest {
        Manifest::module(LETTERS, "Letters", "Keeps letters.", VERSION)
    }

    fn permissions(&self) -> Vec<PermissionDecl> {
        vec![may_write()]
    }

    fn running(&self) -> Vec<RunningDecl> {
        let queue = Arc::clone(&self.queue) as Arc<dyn RunsAlone>;
        vec![runs(QUEUE, queue), runs(COUNT, Arc::new(Count))]
    }

    fn cards(&self) -> Vec<CardDecl> {
        vec![CardDecl {
            record: LETTER,
            title: "Letter".to_owned(),
            cards: Arc::new(LetterCards),
        }]
    }

    fn uses(&self) -> Vec<UseDecl> {
        let answer = |name, module| UseDecl {
            name,
            from_module: module,
            from: self.from.clone(),
            makes: LETTER,
            button: "Write an answer".to_owned(),
            address: "/letters/new?from={from}".to_owned(),
            permission: WRITE,
            area: AreaId::from_static("letters"),
        };
        let absent = ModuleId::from_static("absent");
        vec![
            answer(DeclName::from_static("letters.answer"), LETTERS),
            answer(DeclName::from_static("letters.answer-the-absent"), absent),
        ]
    }

    fn holds(&self) -> Vec<HoldsDecl> {
        vec![answers(self.from.clone(), Arc::new(LetterCards))]
    }
}

/// Never answers for its cards nor what they use, and fails to list its work.
struct Silent;

#[async_trait]
impl Holds for Silent {
    async fn read(
        &self,
        _: &ModuleContext,
        _: &Principal,
        _: ProjectId,
        _: &[Uuid],
        _: usize,
    ) -> ApiResult<InUse> {
        std::future::pending().await
    }
}

#[async_trait]
impl Cards for Silent {
    async fn read(
        &self,
        _: &ModuleContext,
        _: &Principal,
        _: ProjectId,
        _: &[Uuid],
    ) -> ApiResult<Vec<Card>> {
        std::future::pending().await
    }
}

#[async_trait]
impl RunsAlone for Silent {
    async fn list(
        &self,
        _: &ModuleContext,
        _: &Principal,
        _: ProjectId,
    ) -> ApiResult<Vec<Running>> {
        let problem = Problem::conflict("lost", "The list is lost.");
        Err(ApiError::from(problem).log("a line for the log"))
    }
}

impl Module for Silent {
    fn id(&self) -> ModuleId {
        SILENT
    }

    fn manifest(&self) -> Manifest {
        Manifest::module(SILENT, "Silent", "Says nothing.", VERSION)
    }

    fn running(&self) -> Vec<RunningDecl> {
        let mut decl = runs(DeclName::from_static("silent.work"), Arc::new(Self));
        decl.access = AccessRule::signed_in();
        vec![decl]
    }

    fn cards(&self) -> Vec<CardDecl> {
        vec![CardDecl {
            record: LETTER,
            title: "Letter nobody reads".to_owned(),
            cards: Arc::new(Self),
        }]
    }

    fn holds(&self) -> Vec<HoldsDecl> {
        vec![answers(LETTER, Arc::new(Self))]
    }
}

/// Somebody with this role in the workspace.
fn member(scope: &TenantScope, role: Role) -> Principal {
    let own_workspace = WorkspaceId(Uuid::from_u128(3));
    let person = Person {
        id: PersonId(Uuid::from_u128(4)),
        own_workspace,
        role,
    };
    Principal {
        workspace: Workspace {
            id: scope.workspace(),
            name: WorkspaceName::from_static("acme"),
            kind: WorkspaceKind::Team,
        },
        caller: Caller::Account(person),
    }
}

fn registry() -> Registry {
    let registry = Registry::default().module(letters()).module(Silent);
    registry.module(module("search"))
}

#[tokio::test(start_paused = true)]
async fn records_of_every_module_are_shown_in_the_order_asked() {
    let registry = registry();
    assert_eq!(registry.problems(&VERSION), Vec::<String>::new());
    let running = start(&registry, &[]).expect("a host");
    let scope = running.records.add(WorkspaceKind::Team);
    let caller = member(&scope, Role::Viewer);
    let search = running.context("search");

    let of = |module: ModuleId, id| RecordRef::new(module, LETTER, Uuid::from_u128(id));
    let elsewhere = ModuleId::from_static("absent");
    let asked = [
        of(LETTERS, 4),
        of(LETTERS, 3),
        of(SILENT, 1),
        of(LETTERS, 2),
        of(elsewhere, 1),
        of(LETTERS, 40),
    ];
    let shown = search.cards().show(&caller, HERE, &asked).await;
    let cx = running.context("letters");
    let expected = [
        CardAnswer::Card(letter(cx, 4)),
        CardAnswer::Nothing,
        CardAnswer::NotRead(Unavailable::failed("no answer in 2 seconds")),
        CardAnswer::Card(letter(cx, 2)),
        CardAnswer::NotRead(Unavailable::NotInstalled),
        CardAnswer::Nothing,
    ];
    assert_eq!(shown.expect("an answer for each"), expected);

    let many = vec![of(LETTERS, 4); MAX_CARDS + 1];
    let refused = search.cards().show(&caller, HERE, &many).await;
    let refused = refused.expect_err("too many at once").problem;
    assert_eq!(refused.message, "Ask for at most 100 records at once.");

    let switch = |part: &mut ever_pinler_plugin_host::SavedPart| part.on = Some(false);
    running.records.change(&scope, "letters", switch);
    let shown = search.cards().show(&caller, HERE, &asked[..1]).await;
    let off = CardAnswer::NotRead(Unavailable::SwitchedOff);
    assert_eq!(shown.expect("an answer"), [off]);
}

#[tokio::test]
async fn a_search_finds_the_records_of_every_kind() {
    let running = start(&registry(), &[]).expect("a host");
    let scope = running.records.add(WorkspaceKind::Team);
    let caller = member(&scope, Role::Viewer);
    let cards = running.context("search").cards();
    let found = cards.find(&caller, HERE, "Letter", 3).await;
    let found = found.expect("the kinds");
    let titles: Vec<&str> = found.iter().map(|one| one.title.as_str()).collect();
    assert_eq!(titles, ["Letter", "Letter nobody reads"]);
    let letters = found[0].answer.as_ref().expect("letters");
    let titles: Vec<&str> = letters.lines.iter().map(|one| one.title.as_str()).collect();
    assert_eq!(titles, ["Letter 0", "Letter 2", "Letter 4"]);
    assert!(letters.cut, "two more are in this project");
    let unsearched = found[1].answer.as_ref().expect("no search");
    assert!(unsearched.lines.is_empty() && !unsearched.cut);
}

#[tokio::test(start_paused = true)]
async fn a_record_says_where_it_is_in_use() {
    let running = start(&registry(), &[]).expect("a host");
    let scope = running.records.add(WorkspaceKind::Team);
    let caller = member(&scope, Role::Viewer);
    let holds = running.context("search").holds();
    let ids = [3, 4, 5].map(Uuid::from_u128);
    let of_letters = (&LETTERS, &LETTER);
    let found = holds.of(&caller, HERE, of_letters, &ids).await;
    let found = found.expect("an entry for each kind");
    let cx = running.context("letters");
    let answers_3 = Holder {
        held: ids[0],
        card: letter(cx, 4),
    };
    let answers_5 = Holder {
        held: ids[2],
        card: letter(cx, 6),
    };
    let letters = FoundHolders {
        holders: vec![answers_3, answers_5],
        ..FoundHolders::default()
    };
    assert_eq!(found[0].title, "Answers");
    let why = "of this project, and nobody asked for the last one";
    assert_eq!(found[0].answer, Ok(letters), "{why}");
    let silent = Unavailable::failed("no answer in 2 seconds");
    assert_eq!(
        (&found[1].module, &found[1].answer),
        (&SILENT, &Err(silent))
    );
    assert_eq!(found.len(), 2);

    let note = RecordKind::from_static("note");
    let nobody = holds.of(&caller, HERE, (&LETTERS, &note), &ids).await;
    assert_eq!(nobody.expect("an answer"), [], "no kind uses a note");
    let many = vec![ids[0]; MAX_CARDS + 1];
    let refused = holds.of(&caller, HERE, of_letters, &many).await;
    let refused = refused.expect_err("too many at once").problem;
    assert_eq!(refused.message, "Ask for at most 100 records at once.");

    running
        .records
        .change(&scope, "letters", |part| part.on = Some(false));
    let found = holds.of(&caller, HERE, of_letters, &ids).await;
    let found = found.expect("an entry for each kind");
    assert_eq!(found[0].answer, Err(Unavailable::SwitchedOff));
}

/// One that is used often leaves the others their places, and says that there is more, also where some of it is not shown.
#[tokio::test(start_paused = true)]
async fn each_record_says_for_itself_how_much_it_is_in_use() {
    let running = start(&registry(), &[]).expect("a host");
    let scope = running.records.add(WorkspaceKind::Team);
    let caller = member(&scope, Role::Viewer);
    let holds = running.context("search").holds();
    let [often, once] = [OFTEN, 3].map(Uuid::from_u128);
    let of_letters = (&LETTERS, &LETTER);
    let found = holds.of(&caller, HERE, of_letters, &[often, once]).await;
    let found = found.expect("an entry for each kind");
    let letters = found[0].answer.as_ref().expect("the answers");
    let named = |id| letters.holders.iter().filter(move |one| one.held == id);
    assert_eq!(named(often).count(), 11, "the others are elsewhere");
    assert_eq!(named(once).count(), 1);
    assert_eq!(letters.more, [often]);
    assert_eq!(letters.unseen, [often], "without a name");
}

/// The operator left it out, and its records stand in the database all the same.
#[tokio::test(start_paused = true)]
async fn a_module_that_was_left_out_does_not_look_as_if_it_used_nothing() {
    let wanted = [("PINLER_MODULES", "search,letters")];
    let running = start(&registry(), &wanted).expect("a host");
    let scope = running.records.add(WorkspaceKind::Team);
    let caller = member(&scope, Role::Viewer);
    let holds = running.context("search").holds();
    let ids = [Uuid::from_u128(3)];
    let found = holds.of(&caller, HERE, (&LETTERS, &LETTER), &ids).await;
    let found = found.expect("an entry for each kind");
    let could_be_read: Vec<_> = found
        .iter()
        .map(|one| (&one.module, one.answer.is_ok()))
        .collect();
    assert_eq!(could_be_read, [(&LETTERS, true), (&SILENT, false)]);
    assert_eq!(found[1].answer, Err(Unavailable::NotInstalled));
}

#[tokio::test]
async fn work_of_every_module_is_listed_beside_one_that_fails() {
    let running = start(&registry(), &[]).expect("a host");
    let scope = running.records.add(WorkspaceKind::Team);
    let caller = member(&scope, Role::Viewer);
    let work = running.context("search").running();
    let listed = work.list(&caller, HERE).await.expect("the work");
    let names: Vec<&str> = listed.iter().map(|one| one.name.as_str()).collect();
    assert_eq!(names, ["letters.queue", "letters.count", "silent.work"]);
    let queue = listed[0].answer.as_ref().expect("the queue");
    assert_eq!((queue.lines.len(), queue.cut), (MAX_RUNNING, true));
    assert_eq!(queue.lines[0].cost, MonthCost::NotMeasured);
    let failed = Unavailable::failed("a line for the log");
    assert_eq!(listed[2].answer, Err(failed));

    let week = TEST_NOW..TEST_NOW + time::Duration::WEEK;
    let dated = work.dates(&caller, HERE, week).await.expect("the dates");
    let sends = dated[0].answer.as_ref().expect("the queue");
    assert_eq!(sends.lines[0].what, "40 letters");
    assert_eq!(sends.lines[0].part_of, Some(ROUND));
    let count = dated[1].answer.as_ref().expect("the count");
    assert!(count.lines.is_empty(), "work without dates");
}

#[tokio::test]
async fn a_line_is_paused_by_whoever_may_do_it_on_its_own_page() {
    let database = TestDatabase::migrated([]).await;
    let letters = letters();
    let queue = Arc::clone(&letters.queue);
    let registry = Registry::default().module(letters).module(module("search"));
    let running = start(&registry, &[]).expect("a host");
    let scope = running.records.add(WorkspaceKind::Team);
    let db = database.app().await;
    let txn = db.tenant_txn(&scope).await.expect("a transaction");
    let work = running.context("search").running();
    let permits = Permits::new(Grants::new(Vec::new(), vec![may_write()]), false);
    let [owner, editor] = [Role::Owner, Role::Editor].map(|role| member(&scope, role));

    let refused = work
        .pause(&txn, &permits, &editor, &QUEUE, Uuid::nil())
        .await;
    let refused = refused.expect_err("an editor writes no letters").problem;
    assert_eq!(refused.code, "permission_required");
    assert!(!queue.0.load(Ordering::SeqCst), "it goes on");
    let paused = work
        .pause(&txn, &permits, &owner, &QUEUE, Uuid::nil())
        .await;
    paused.expect("paused");
    assert!(queue.0.load(Ordering::SeqCst), "paused");
    let goes_on = work
        .go_on(&txn, &permits, &owner, &QUEUE, Uuid::nil())
        .await;
    goes_on.expect("it goes on");
    assert!(!queue.0.load(Ordering::SeqCst), "it goes on again");

    let refused = work
        .pause(&txn, &permits, &owner, &COUNT, Uuid::nil())
        .await;
    let refused = refused.expect_err("no switch").problem;
    assert_eq!(refused.message, "This cannot be paused here.");
}

#[tokio::test]
async fn a_use_is_offered_where_its_record_can_be_shown() {
    let running = start(&registry(), &[]).expect("a host");
    let scope = running.records.add(WorkspaceKind::Team);
    let search = running.context("search");
    let offered = search.uses(&scope).await.expect("the uses");
    assert_eq!(offered.len(), 1, "the other module is not in this build");
    let letter = RecordRef::new(LETTERS, LETTER, Uuid::from_u128(4));
    assert!(offered[0].takes(&letter));
    running
        .records
        .change(&scope, "letters", |part| part.on = Some(false));
    assert_eq!(search.uses(&scope).await, Ok(Vec::new()));

    let note = RecordKind::from_static("note");
    let of_notes = Letters {
        from: note,
        ..letters()
    };
    let registry = Registry::default().module(of_notes);
    let expected = [
        "letters: use letters.answer takes a note, and letters declares no card of it",
        "letters: a letter holds a note, and letters declares no card of it",
    ];
    assert_eq!(registry.problems(&VERSION), expected);
}
