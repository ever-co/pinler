// SPDX-License-Identifier: Apache-2.0
//! What outlives an address, a key and a workspace, and two that say something at the same moment.

use ever_pinler_core::name::TableName;
use ever_pinler_core::principal::{Caller, Principal};
use ever_pinler_core::problem::Problem;
use ever_pinler_delivery_api::{EntryId, LiftEntry, LiftedBy, LiftedEntry, OwnerInPerson};
use ever_pinler_module_api::{Erasing, ExportSink, OnePerson, Personal, PlanError};
use sea_orm::QueryOrder as _;
use serde_json::Value;

use super::*;
use crate::tables::BLOCKS;

pub(crate) const NEWS: AudienceId = AudienceId(Uuid::from_u128(1));

/// A project of Acme and the list as it asks for it.
pub(crate) struct Desk {
    pub(crate) bench: ModuleBench,
    pub(crate) list: Arc<dyn DeliverySuppression>,
    pub(crate) acme: Workspace,
    pub(crate) boats: ProjectId,
}

pub(crate) fn at(address: &str) -> Addressee {
    Addressee::Address(WrittenAddress::from(address))
}

pub(crate) fn entry(project: ProjectId, who: EntryFor, reason: EntryReason) -> AddEntry {
    let levels = [Level::Workspace, Level::Project, Level::Audience(NEWS)];
    let level = levels.into_iter().find(|one| reason.goes_as_far_as(*one));
    AddEntry {
        project,
        who,
        level: level.expect("every reason has a level"),
        reason,
        at: TEST_NOW,
        because: None,
        note: Some("They wrote to us.".to_owned()),
        actor: Actor::LocalOwner,
    }
}

pub(crate) fn by_address(address: &str) -> EntryFor {
    EntryFor::Address(WrittenAddress::from(address))
}

impl Desk {
    pub(crate) async fn new() -> Self {
        Self::over(ModuleBench::new().await)
    }

    fn over(bench: ModuleBench) -> Self {
        let [acme, _] = two_workspaces();
        Self {
            list: bench.suppression(),
            boats: bench.site(&acme, "boats.test"),
            bench,
            acme,
        }
    }

    /// The same database once the server started again with another key.
    async fn with_keys(self, variables: &[(&str, &str)]) -> Self {
        let ModuleBench {
            database,
            neighbours,
            ..
        } = self.bench;
        let bench = ModuleBench::over(database, neighbours, variables).await;
        Self {
            list: bench.suppression(),
            bench,
            ..self
        }
    }

    pub(crate) async fn add(&self, entry: AddEntry) -> AddedEntry {
        let added = self.try_to_add(entry).await;
        added.expect("an answer").expect("an entry")
    }

    pub(crate) async fn try_to_add(&self, entry: AddEntry) -> Answer<Result<AddedEntry, Problem>> {
        let txn = self.bench.begin(self.acme.id).await;
        let added = self.list.add(&call_in(&self.acme), &txn, entry).await;
        self.bench.keep(txn).await;
        added
    }

    pub(crate) async fn owner_lifts(&self, entry: Uuid) -> Result<Option<LiftedEntry>, Problem> {
        let owner = Principal {
            workspace: self.acme.clone(),
            caller: Caller::LocalOwner,
        };
        let asked = LiftEntry::ByOwner {
            entry: EntryId(entry),
            why: "They asked for it by phone.".to_owned(),
            owner: OwnerInPerson::of(&owner).expect("an owner"),
        };
        let txn = self.bench.begin(self.acme.id).await;
        let lifted = self.list.lift(&call_in(&self.acme), &txn, asked).await;
        self.bench.keep(txn).await;
        lifted.expect("an answer")
    }

    async fn asked(&self, workspace: &Workspace, project: ProjectId, who: Addressee) -> Standing {
        let asked = AskBlocks {
            project,
            audience: Some(NEWS),
            people: vec![who],
        };
        let found = self.list.ask(&call_in(workspace), asked).await;
        found.expect("an answer").remove(0)
    }

    pub(crate) async fn reasons(&self, project: ProjectId, address: &str) -> Vec<BlockReason> {
        let standing = self.asked(&self.acme, project, at(address)).await;
        standing.blocks.iter().map(|block| block.reason).collect()
    }

    pub(crate) async fn rows(&self, workspace: &Workspace) -> Vec<block::Model> {
        let txn = self.bench.begin(workspace.id).await;
        let rows = block::Entity::find().order_by_asc(block::Column::Id);
        let rows = rows.all(txn.conn()).await.expect("the entries");
        self.bench.keep(txn).await;
        rows
    }

    /// Moves everything of Acme into Birch, as when somebody signs in who has a workspace.
    async fn move_to(&self, birch: &Workspace) {
        let owner = self.bench.database.owner().await;
        let txn = owner.txn().await.expect("a transaction");
        let cx = self.bench.host.context(&DeliveryModule);
        let moved = DeliveryPlan
            .relocate(&cx, &txn, self.acme.id, birch.id)
            .await;
        moved.expect("moved");
        txn.commit().await.expect("kept");
    }
}

#[tokio::test]
async fn an_erase_takes_every_word_and_the_no_stays() {
    let desk = Desk::new().await;
    let addresses = ["ines@example.com", "ines@example.org"];
    let ids = desk
        .bench
        .add_person(&desk.acme, desk.boats, &addresses)
        .await;
    let person = EntryFor::Contact(ids[0]);
    desk.add(entry(desk.boats, person.clone(), EntryReason::Complaint))
        .await;
    let before = desk.rows(&desk.acme).await.remove(0);
    assert_eq!(before.shown.as_deref(), Some("ines@example.com"));
    assert_eq!(before.others, ["ines@example.org"]);
    assert_eq!(before.contact_id, Some(ids[0].uuid()));

    desk.add(entry(desk.boats, person, EntryReason::Erased))
        .await;
    for row in desk.rows(&desk.acme).await {
        let words = (row.shown, row.others, row.contact_id, row.note);
        assert_eq!(words, (None, Vec::new(), None, None), "{:?}", row.reason);
    }
    let elsewhere = ProjectId(SystemIds.next());
    for address in addresses {
        let reasons = desk.reasons(elsewhere, address).await;
        assert_eq!(reasons, [BlockReason::Complaint, BlockReason::Erased]);
    }
}

impl Desk {
    /// Runs the plan for a person, as the host does it in every module, and says what it exported before.
    async fn erased_by_the_host(&self, person: OnePerson) -> Vec<Value> {
        let Personal::Held(plan) = DeliveryPlan.personal() else {
            panic!("the list is about people");
        };
        let cx = self.bench.host.context(&DeliveryModule);
        let txn = self.bench.begin(self.acme.id).await;
        let mut told = Told::default();
        let done = plan.export_person(&cx, &txn, &person, &mut told).await;
        done.expect("what is known");
        for _ in 0..2 {
            let step = plan.erase_person(&cx, &txn, &person).await;
            assert_eq!(step.expect("erased"), Erasing::Done);
        }
        self.bench.keep(txn).await;
        told.0
    }

    /// The addresses that still stand on the list, in the order they came.
    async fn shown(&self) -> Vec<Option<String>> {
        let rows = self.rows(&self.acme).await.into_iter();
        rows.map(|row| row.shown).collect()
    }
}

#[derive(Default)]
struct Told(Vec<Value>);

#[async_trait]
impl ExportSink for Told {
    async fn row(&mut self, table: &TableName, row: Value) -> Result<(), PlanError> {
        assert_eq!(*table, BLOCKS);
        self.0.push(row);
        Ok(())
    }
}

#[tokio::test]
async fn the_host_takes_the_words_about_a_person_and_lifts_nothing() {
    let desk = Desk::new().await;
    // Before anybody knew that the address is hers.
    let early = by_address("ines@example.com");
    desk.add(entry(desk.boats, early, EntryReason::UnsubscribeAll))
        .await;
    let ids = desk
        .bench
        .add_person(&desk.acme, desk.boats, &["ines@example.com"])
        .await;
    let ines = EntryFor::Contact(ids[0]);
    desk.add(entry(desk.boats, ines, EntryReason::Complaint))
        .await;
    let tom = by_address("tom@example.com");
    desk.add(entry(desk.boats, tom, EntryReason::Complaint))
        .await;

    let person = OnePerson {
        ids,
        project: None,
        before: None,
    };
    let told = desk.erased_by_the_host(person.clone()).await;
    let reasons: Vec<&Value> = told.iter().map(|row| &row["reason"]).collect();
    assert_eq!(reasons, ["unsubscribe-all", "complaint"]);
    let shown = |row: &Value| row["shown"] == "ines@example.com" && row.get("mark").is_none();
    assert!(told.iter().all(shown), "{told:?}");

    let tom = Some("tom@example.com".to_owned());
    assert_eq!(desk.shown().await, [None, None, tom]);
    let reasons = desk.reasons(desk.boats, "ines@example.com").await;
    let both = [BlockReason::UnsubscribeAll, BlockReason::Complaint];
    assert_eq!(reasons, both, "the address is still blocked");
}

#[tokio::test]
async fn an_erase_leaves_what_was_noted_after_the_person_came_back() {
    let desk = Desk::new().await;
    let addresses = ["ines@example.com"];
    let ids = desk.bench.add_person(&desk.acme, desk.boats, &addresses);
    let ids = ids.await;
    let who = EntryFor::Contact(ids[0]);
    desk.add(entry(desk.boats, who.clone(), EntryReason::Complaint))
        .await;
    let back = TEST_NOW + Duration::DAY;
    desk.bench.host.clock().advance(Duration::DAY);
    desk.add(entry(desk.boats, who, EntryReason::NotThisProduct))
        .await;
    let person = OnePerson {
        ids,
        project: Some(desk.boats),
        before: Some(back),
    };
    assert_eq!(desk.erased_by_the_host(person).await.len(), 1);
    let kept = Some("ines@example.com".to_owned());
    assert_eq!(desk.shown().await, [None, kept]);
}

#[tokio::test]
async fn an_erase_in_one_project_leaves_the_words_of_the_others() {
    let desk = Desk::new().await;
    let tents = ProjectId(SystemIds.next());
    let mut ids = Vec::new();
    for project in [desk.boats, tents] {
        let one = desk
            .bench
            .add_person(&desk.acme, project, &["ines@example.com"])
            .await;
        desk.add(entry(
            project,
            EntryFor::Contact(one[0]),
            EntryReason::Complaint,
        ))
        .await;
        ids.extend(one);
    }
    let person = OnePerson {
        ids,
        project: Some(desk.boats),
        before: None,
    };
    assert_eq!(desk.erased_by_the_host(person).await.len(), 1);
    let kept = Some("ines@example.com".to_owned());
    assert_eq!(desk.shown().await, [None, kept]);
    let said = [BlockReason::Complaint];
    for project in [desk.boats, tents] {
        assert_eq!(desk.reasons(project, "ines@example.com").await, said);
    }
}

#[tokio::test]
async fn a_no_outlives_a_new_key_of_the_vault() {
    let desk = Desk::new().await;
    let tom = || by_address("tom@example.com");
    desk.add(entry(desk.boats, tom(), EntryReason::UnsubscribeAll))
        .await;
    let marks = async |desk: &Desk| {
        let txn = desk.bench.begin(desk.acme.id).await;
        let marks = block_mark::Entity::find().all(txn.conn()).await;
        desk.bench.keep(txn).await;
        marks.expect("the marks")
    };
    let first = marks(&desk).await;
    let both = [
        ("PINLER_CREDENTIALS_SECRET", SECOND),
        ("PINLER_CREDENTIALS_SECRET_BEFORE", FIRST),
    ];
    let desk = desk.with_keys(&both).await;
    let said = [BlockReason::UnsubscribeAll];
    assert_eq!(desk.reasons(desk.boats, "tom@example.com").await, said);
    let again = entry(desk.boats, tom(), EntryReason::UnsubscribeAll);
    assert!(!desk.add(again).await.is_new);
    assert_eq!(marks(&desk).await, first, "the same mark");
}

#[tokio::test]
async fn a_list_that_cannot_be_read_frees_nobody() {
    let desk = Desk::new().await;
    let tom = by_address("tom@example.com");
    desk.add(entry(desk.boats, tom, EntryReason::Complaint))
        .await;
    let desk = desk
        .with_keys(&[("PINLER_CREDENTIALS_SECRET", SECOND)])
        .await;
    let asked = AskBlocks {
        project: desk.boats,
        audience: None,
        people: vec![at("tom@example.com")],
    };
    let error = desk.list.ask(&call_in(&desk.acme), asked).await;
    let error = error.expect_err("no answer");
    assert_eq!(
        (error.kind, &*error.code),
        (Failure::Permanent, "list_unreadable")
    );
    assert!(!error.log.contains("tom"), "{}", error.log);

    let txn = desk.bench.begin(desk.acme.id).await;
    let ada = entry(
        desk.boats,
        by_address("ada@example.com"),
        EntryReason::Complaint,
    );
    let error = desk.list.add(&call_in(&desk.acme), &txn, ada).await;
    assert_eq!(
        error.expect_err("no answer").code,
        "list_unreadable",
        "no second key"
    );
}

#[tokio::test]
async fn a_no_comes_along_into_a_workspace_with_a_key_of_its_own() {
    let desk = Desk::new().await;
    let [_, birch] = two_workspaces();
    let theirs = ProjectId(SystemIds.next());
    let txn = desk.bench.begin(birch.id).await;
    let ada = entry(
        theirs,
        by_address("ada@example.com"),
        EntryReason::Complaint,
    );
    let added = desk.list.add(&call_in(&birch), &txn, ada).await;
    added.expect("an answer").expect("an entry");
    desk.bench.keep(txn).await;
    for reason in [EntryReason::UnsubscribeAll, EntryReason::Erased] {
        desk.add(entry(desk.boats, by_address("tom@example.com"), reason))
            .await;
    }
    desk.move_to(&birch).await;

    assert_eq!(desk.rows(&desk.acme).await.len(), 0);
    let reasons = async |address: &str| {
        let standing = desk.asked(&birch, theirs, at(address)).await;
        standing
            .blocks
            .iter()
            .map(|one| one.reason)
            .collect::<Vec<_>>()
    };
    let both = [BlockReason::UnsubscribeAll, BlockReason::Erased];
    assert_eq!(reasons("tom@example.com").await, both);
    assert_eq!(reasons("ada@example.com").await, [BlockReason::Complaint]);

    let txn = desk.bench.begin(birch.id).await;
    let again = entry(
        theirs,
        by_address("tom@example.com"),
        EntryReason::UnsubscribeAll,
    );
    let again = desk.list.add(&call_in(&birch), &txn, again).await;
    desk.bench.keep(txn).await;
    let again = again.expect("an answer").expect("an entry");
    assert!(!again.is_new, "found by the key it came with");
}

#[tokio::test]
async fn what_held_for_all_holds_for_all_where_it_comes_to() {
    let desk = Desk::new().await;
    let [_, birch] = two_workspaces();
    let tom = || by_address("tom@example.com");
    desk.bench.separate_clients(&desk.acme, true).await;
    desk.add(entry(desk.boats, tom(), EntryReason::Complaint))
        .await;
    let elsewhere = ProjectId(SystemIds.next());
    assert_eq!(desk.reasons(elsewhere, "tom@example.com").await, []);
    desk.bench.separate_clients(&desk.acme, false).await;
    desk.bench.separate_clients(&birch, true).await;
    desk.move_to(&birch).await;
    let standing = desk.asked(&birch, elsewhere, at("tom@example.com")).await;
    assert_eq!(standing.blocks.len(), 1);
}

#[tokio::test]
async fn a_no_that_is_said_again_after_the_yes_stays() {
    let desk = Desk::new().await;
    let ids = desk
        .bench
        .add_person(&desk.acme, desk.boats, &["ines@example.com"])
        .await;
    let says_no = |at: OffsetDateTime| AddEntry {
        at,
        ..entry(
            desk.boats,
            EntryFor::Contact(ids[0]),
            EntryReason::UnsubscribeAll,
        )
    };
    desk.add(says_no(TEST_NOW)).await;
    let again = desk.add(says_no(TEST_NOW + Duration::HOUR * 2)).await;
    assert!(!again.is_new);
    let confirms = async |at: OffsetDateTime| {
        let word = SignedUpAgain {
            contact: ids[0],
            project: desk.boats,
            audience: NEWS,
            consent: SystemIds.next(),
            at,
        };
        let txn = desk.bench.begin(desk.acme.id).await;
        let lifted = desk
            .list
            .signed_up_again(&call_in(&desk.acme), &txn, word)
            .await;
        desk.bench.keep(txn).await;
        lifted.expect("an answer").expect("what was lifted").len()
    };
    assert_eq!(confirms(TEST_NOW + Duration::HOUR).await, 0);
    assert_eq!(desk.reasons(desk.boats, "ines@example.com").await.len(), 1);
    assert_eq!(confirms(TEST_NOW + Duration::HOUR * 3).await, 1);
    let row = desk.rows(&desk.acme).await.remove(0);
    assert_eq!(
        (row.lifted_by, row.lifted_why),
        (None, None),
        "the person did"
    );
    assert!(row.consent_id.is_some());
}

#[tokio::test]
async fn two_that_say_the_same_at_once_make_one_entry() {
    let desk = Desk::new().await;
    let says = || {
        entry(
            desk.boats,
            by_address("tom@example.com"),
            EntryReason::Complaint,
        )
    };
    let (one, other) = tokio::join!(desk.add(says()), desk.add(says()));
    assert_eq!(one.entry, other.entry);
    assert_eq!(desk.rows(&desk.acme).await.len(), 1);
    let types = desk.bench.host.events().into_iter();
    let types: Vec<String> = types.map(|one| one.event_type.to_string()).collect();
    assert_eq!(types, ["delivery.address.suppressed.v1"], "told once");
}

#[tokio::test]
async fn an_entry_with_two_causes_is_lifted_one_by_one() {
    let desk = Desk::new().await;
    let tents = ProjectId(SystemIds.next());
    let complains = |project| {
        entry(
            project,
            by_address("tom@example.com"),
            EntryReason::Complaint,
        )
    };
    desk.add(complains(desk.boats)).await;
    desk.add(complains(tents)).await;
    let rows = desk.rows(&desk.acme).await;
    let first = desk.owner_lifts(rows[0].id).await;
    assert_eq!(first, Ok(None), "the other one still says it");
    assert_eq!(desk.reasons(desk.boats, "tom@example.com").await.len(), 1);
    let last = desk.owner_lifts(rows[1].id).await.expect("lifted");
    assert!(last.is_some());
    assert_eq!(desk.reasons(desk.boats, "tom@example.com").await, []);
}

#[tokio::test]
async fn a_transaction_of_another_workspace_is_a_mistake() {
    let desk = Desk::new().await;
    let [_, birch] = two_workspaces();
    let txn = desk.bench.begin(birch.id).await;
    let tom = entry(
        desk.boats,
        by_address("tom@example.com"),
        EntryReason::Complaint,
    );
    let error = desk.list.add(&call_in(&desk.acme), &txn, tom).await;
    assert_eq!(error.expect_err("a mistake").code, "other_workspace");
}

#[tokio::test]
async fn five_hundred_people_are_answered_with_as_many_questions_as_one() {
    let desk = Desk::new().await;
    let number = |number: usize| format!("person-{number}@company-{number}.example.com");
    for one in [0, 250, 499] {
        let who = by_address(&number(one));
        desk.add(entry(desk.boats, who, EntryReason::UnsubscribeAll))
            .await;
    }
    let company = EntryFor::Company("company-7.example.com".to_owned());
    desk.add(entry(desk.boats, company, EntryReason::Manual))
        .await;
    let asked = AskBlocks {
        project: desk.boats,
        audience: Some(NEWS),
        people: (0..MAX_PEOPLE).map(|one| at(&number(one))).collect(),
    };
    let begun = std::time::Instant::now();
    let found = desk.list.ask(&call_in(&desk.acme), asked).await;
    let took = begun.elapsed();
    let found = found.expect("an answer");
    let blocked = found.iter().enumerate().filter(|(_, one)| !one.is_free());
    let blocked: Vec<usize> = blocked.map(|(place, _)| place).collect();
    assert_eq!(blocked, [0, 7, 250, 499]);
    assert!(took.as_secs() < 5, "{took:?}");
}

/// The record a "no" came with, which another module owns.
#[test]
fn a_record_is_read_back_as_it_was_written() {
    let (module, kind) = (
        ModuleId::from_static("inbox"),
        RecordKind::from_static("message"),
    );
    let record = RecordRef::new(module, kind, SystemIds.next());
    assert_eq!(RecordRef::read(&record.to_string()), Some(record));
}

/// Every level with every reason it may have, for projects that are separate clients and for those that are not: where a
/// "no" is heard, and whether an owner takes it back.
#[tokio::test]
async fn each_reason_goes_as_far_as_it_may_and_ends_as_it_may() {
    for separate in [false, true] {
        let desk = Desk::new().await;
        desk.bench.separate_clients(&desk.acme, separate).await;
        let tents = ProjectId(SystemIds.next());
        let mut seen = 0;
        for reason in EntryReason::ALL {
            for level in [Level::Workspace, Level::Project, Level::Audience(NEWS)] {
                let tom = format!("tom-{seen}@example.com");
                let asked = AddEntry {
                    level,
                    ..entry(desk.boats, by_address(&tom), reason)
                };
                let added = desk.try_to_add(asked).await;
                if !reason.goes_as_far_as(level) {
                    let mistake = added.expect_err("a level it does not have");
                    assert_eq!(mistake.code, "wrong_level", "{reason:?} {level:?}");
                    continue;
                }
                seen += 1;
                let case = format!("{reason:?} {level:?}, separate: {separate}");
                let added = added.expect(&case).expect(&case);
                let id = added.entry.expect(&case);
                let is_for_one = separate && reason.is_of_one_client();
                let is_heard = level == Level::Workspace && !is_for_one;
                let said = [BlockReason::from(reason)];
                assert_eq!(desk.reasons(desk.boats, &tom).await, said, "{case}");
                let elsewhere = desk.reasons(tents, &tom).await;
                assert_eq!(!elsewhere.is_empty(), is_heard, "{case}");
                let refusal = desk
                    .owner_lifts(id.uuid())
                    .await
                    .map_err(|refused| refused.code);
                let expected = match reason.lifted_by() {
                    LiftedBy::Owner => Ok(Some(LiftedEntry { level, reason })),
                    LiftedBy::ThePerson => Err("person_lifts".into()),
                    LiftedBy::Nobody => Err("never_lifted".into()),
                };
                assert_eq!(refusal, expected, "{case}");
                let is_free = desk.reasons(desk.boats, &tom).await.is_empty();
                assert_eq!(is_free, expected.is_ok(), "{case}");
            }
        }
        assert_eq!(seen, 9);
    }
}
