// SPDX-License-Identifier: Apache-2.0
//! Somebody is erased: what is about them goes, and what stays leads to nobody.

use ever_pinler_core::id::{IdGenerator as _, SystemIds, WorkspaceId};
use ever_pinler_core::scope::TenantScope;
use ever_pinler_db::testing::TestDatabase;
use ever_pinler_module_api::testing::TestHost;
use ever_pinler_module_api::{DataPlan as _, Personal};
use ever_pinler_projects_api::ProjectId;
use ever_pinler_test_utils::{TEST_NOW, two_workspaces};
use serde_json::Value;
use time::{Duration, OffsetDateTime};

use super::*;
use crate::SubscribersModule;
use crate::data::tests::Rows;
use crate::tables::tests::{a_link, a_member, a_signup, a_visit, database};

const BOATS: Uuid = Uuid::from_u128(7);
const CARS: Uuid = Uuid::from_u128(17);

struct Bench {
    database: TestDatabase,
    host: TestHost,
    workspace: WorkspaceId,
}

impl Bench {
    async fn new() -> Self {
        let database = database().await;
        let host = TestHost::new(database.app().await);
        let [acme, _] = two_workspaces();
        Self {
            database,
            host,
            workspace: acme.id,
        }
    }

    async fn begin(&self) -> TenantTxn {
        let scope = TenantScope::for_workspace(self.workspace);
        let app = self.database.app().await;
        app.tenant_txn(&scope).await.expect("a transaction")
    }

    /// Somebody signed up in a project at this moment: a membership, its link, the record and the visit.
    async fn signed_up(&self, contact: ContactId, project: Uuid, at: OffsetDateTime) {
        let txn = self.begin().await;
        let audience = SystemIds.next();
        let member = membership::ActiveModel {
            project_id: Set(project),
            created_at: Set(at),
            since: Set(at),
            ..a_member(&txn, audience, contact.uuid())
        };
        let member = member.insert(txn.conn()).await.expect("a membership");
        let event = consent_event::ActiveModel {
            project_id: Set(project),
            audience_id: Set(Some(audience)),
            membership_id: Set(Some(member.id)),
            at: Set(at),
            noted_at: Set(at),
            ..a_signup(&txn, PersonMark::of(contact).uuid())
        };
        let event = event.insert(txn.conn()).await.expect("a sign-up");
        let visit = a_visit(&txn, event.id, contact.uuid());
        visit.insert(txn.conn()).await.expect("a visit");
        let link = a_link(&txn, member.id, event.id);
        link.insert(txn.conn()).await.expect("a link");
        txn.commit().await.expect("kept");
    }

    /// Everything this module gives out about somebody.
    async fn held(&self, person: &OnePerson) -> Vec<(TableName, Value)> {
        let txn = self.begin().await;
        let cx = self.host.context(&SubscribersModule);
        let mut rows = Rows::default();
        let plan = the_plan();
        let given = plan.export_person(&cx, &txn, person, &mut rows).await;
        given.expect("an export");
        rows.0
    }

    /// Asks until nothing is left, as the host does, and answers how many steps it took.
    async fn erase(&self, person: &OnePerson) -> usize {
        let cx = self.host.context(&SubscribersModule);
        for step in 1.. {
            let txn = self.begin().await;
            let erased = the_plan().erase_person(&cx, &txn, person).await;
            txn.commit().await.expect("kept");
            if erased.expect("a step") == Erasing::Done {
                return step;
            }
        }
        unreachable!("it ends")
    }

    async fn links(&self) -> u64 {
        let txn = self.begin().await;
        let count = confirm_route::Entity::find().count(txn.conn()).await;
        count.expect("a number")
    }
}

fn the_plan() -> std::sync::Arc<dyn PersonPlan> {
    let Personal::Held(plan) = SubscribersPlan.personal() else {
        unreachable!("the module keeps who is in an audience");
    };
    plan
}

fn everywhere(ids: &[ContactId]) -> OnePerson {
    OnePerson {
        ids: ids.to_vec(),
        project: None,
        before: None,
    }
}

fn somebody_new() -> ContactId {
    ContactId(SystemIds.next())
}

fn tables_of(rows: &[(TableName, Value)]) -> Vec<TableName> {
    rows.iter().map(|(table, _)| table.clone()).collect()
}

#[tokio::test]
async fn an_erase_leaves_the_record_and_nothing_that_leads_to_the_person() {
    let bench = Bench::new().await;
    // Ines had another id before two people became one.
    let [ines, before, mia] = [(); 3].map(|()| somebody_new());
    for contact in [ines, before, mia] {
        bench.signed_up(contact, BOATS, TEST_NOW).await;
    }
    let her = everywhere(&[ines, before]);
    let held = bench.held(&her).await;
    let tables = [MEMBERSHIPS, CONSENT_EVENTS, CONSENT_DETAILS];
    let twice: Vec<TableName> = tables
        .iter()
        .flat_map(|one| [one.clone(), one.clone()])
        .collect();
    assert_eq!(tables_of(&held), twice);

    assert_eq!(bench.erase(&her).await, 1);
    let left = bench.held(&her).await;
    // Each sign-up, and that it ended.
    assert_eq!(tables_of(&left), vec![CONSENT_EVENTS; 4]);
    let kinds: Vec<&Value> = left.iter().map(|(_, row)| &row["kind"]).collect();
    assert_eq!(kinds.iter().filter(|kind| **kind == "erasure").count(), 2);
    let text = serde_json::to_string(&left.iter().map(|(_, row)| row).collect::<Vec<_>>());
    let text = text.expect("JSON");
    for id in [ines, before] {
        assert!(!text.contains(&id.uuid().to_string()), "{text}");
    }
    assert!(!text.contains("192.0.2.7"), "{text}");

    assert_eq!(bench.held(&everywhere(&[mia])).await.len(), 3, "Mia stays");
    assert_eq!(bench.links().await, 1, "and so does her link");
    assert_eq!(bench.erase(&her).await, 1);
    assert_eq!(bench.held(&her).await, left, "asking again changes nothing");
}

#[tokio::test]
async fn an_erase_in_one_project_leaves_the_others_and_what_came_after_it() {
    let bench = Bench::new().await;
    let ines = somebody_new();
    let order = TEST_NOW + Duration::hours(1);
    let later = order + Duration::hours(1);
    bench.signed_up(ines, BOATS, TEST_NOW).await;
    bench.signed_up(ines, CARS, TEST_NOW).await;
    bench.signed_up(ines, BOATS, later).await;
    let in_boats = OnePerson {
        project: Some(ProjectId(BOATS)),
        before: Some(order),
        ..everywhere(&[ines])
    };
    bench.erase(&in_boats).await;
    let mut left = bench.held(&everywhere(&[ines])).await;
    left.retain(|(table, _)| *table != CONSENT_EVENTS);
    assert_eq!(
        tables_of(&left),
        [MEMBERSHIPS, MEMBERSHIPS, CONSENT_DETAILS, CONSENT_DETAILS]
    );
    let text = serde_json::to_string(&left[0].1).expect("JSON") + &left[1].1.to_string();
    assert!(text.contains(&CARS.to_string()), "{text}");
    assert!(text.contains(&BOATS.to_string()), "{text}");
}

/// Somebody may have said something very often. No transaction takes all of it.
#[tokio::test]
async fn many_visits_go_step_by_step() {
    let bench = Bench::new().await;
    let ines = somebody_new();
    let txn = bench.begin().await;
    let (mut events, mut visits) = (Vec::new(), Vec::new());
    for _ in 0..=STEP {
        let event = a_signup(&txn, PersonMark::of(ines).uuid());
        visits.push(a_visit(&txn, *event.id.as_ref(), ines.uuid()));
        events.push(event);
    }
    let noted = consent_event::Entity::insert_many(events).exec_without_returning(txn.conn());
    noted.await.expect("sign-ups");
    let noted = consent_detail::Entity::insert_many(visits).exec_without_returning(txn.conn());
    noted.await.expect("visits");
    txn.commit().await.expect("kept");
    let her = everywhere(&[ines]);
    assert_eq!(bench.erase(&her).await, 2);
    let left = tables_of(&bench.held(&her).await);
    assert!(left.iter().all(|table| *table == CONSENT_EVENTS));
}
