// SPDX-License-Identifier: Apache-2.0
//! Projects that are separate clients, companies nobody can mean, and the audiences somebody left.

use ever_pinler_delivery_api::{AskClients, ImportEntries, ImportOrigin, ImportedEntry};
use ever_pinler_people_api::KnownBy;

use super::kept::{Desk, at, by_address, entry};
use super::*;

impl Desk {
    /// Asks the list itself, in the words of this module.
    async fn list_says<T>(&self, asks: impl AsyncFnOnce(DoNotWrite<'_>) -> T) -> T {
        let cx = self.bench.host.context(&DeliveryModule);
        let txn = self.bench.begin(self.acme.id).await;
        let said = asks(DoNotWrite { cx: &cx, txn: &txn }).await;
        self.bench.keep(txn).await;
        said
    }

    async fn held_by_one(&self) -> u64 {
        let count = self.list_says(async |list| list.held_by_one().await);
        count.await.expect("a count")
    }
}

fn number(count: usize) -> String {
    format!("person{count}@example.com")
}

#[tokio::test]
async fn nobody_is_told_anything_about_a_project_that_is_gone() {
    let desk = Desk::new().await;
    let gone = ProjectId(SystemIds.next());
    let service = desk.bench.suppression();
    let txn = desk.bench.begin(desk.acme.id).await;
    let mut separate = Vec::new();
    for project in [desk.boats, gone] {
        let asked = AskClients { project };
        let clients = service.clients(&call_in(&desk.acme), &txn, asked).await;
        separate.push(clients.expect("an answer").separate);
    }
    desk.bench.keep(txn).await;
    assert_eq!(separate, [false, true]);
}

#[tokio::test]
async fn twelve_entries_of_single_projects_hold_for_all_after_the_switch_back() {
    let desk = Desk::new().await;
    let tents = desk.bench.site(&desk.acme, "tents.test");
    let before = by_address("before@example.com");
    desk.add(entry(desk.boats, before, EntryReason::Complaint))
        .await;
    desk.bench.separate_clients(&desk.acme, true).await;
    for count in 0..6 {
        let who = || by_address(&number(count));
        desk.add(entry(desk.boats, who(), EntryReason::Complaint))
            .await;
        desk.add(entry(tents, who(), EntryReason::UnsubscribeAll))
            .await;
    }
    // The same once more is no other entry, and these hold for all anyway.
    desk.add(entry(
        tents,
        by_address(&number(0)),
        EntryReason::UnsubscribeAll,
    ))
    .await;
    for reason in [EntryReason::HardBounce, EntryReason::Legal] {
        desk.add(entry(tents, by_address("dead@example.com"), reason))
            .await;
    }
    let [complained, never] = [BlockReason::Complaint, BlockReason::UnsubscribeAll];
    assert_eq!(desk.held_by_one().await, 12);
    assert_eq!(desk.reasons(desk.boats, &number(3)).await, [complained]);
    assert_eq!(desk.reasons(tents, &number(3)).await, [never]);
    let before = desk.reasons(tents, "before@example.com").await;
    assert_eq!(before, [complained], "nothing from before is loosened");

    desk.bench.separate_clients(&desk.acme, false).await;
    assert_eq!(desk.held_by_one().await, 0);
    for project in [desk.boats, tents] {
        for count in 0..6 {
            let reasons = desk.reasons(project, &number(count)).await;
            assert_eq!(reasons, [never, complained]);
        }
    }

    // Once they are separate again, only what comes from now on holds for one project.
    desk.bench.separate_clients(&desk.acme, true).await;
    assert_eq!(desk.held_by_one().await, 0);
    let both = [never, complained];
    assert_eq!(desk.reasons(tents, &number(3)).await, both);
    let late = by_address("late@example.com");
    desk.add(entry(desk.boats, late, EntryReason::Complaint))
        .await;
    assert_eq!(desk.held_by_one().await, 1);
    assert_eq!(desk.reasons(tents, "late@example.com").await, []);
}

#[tokio::test]
async fn the_same_no_of_two_clients_becomes_one_entry_with_two_causes() {
    let desk = Desk::new().await;
    let tents = desk.bench.site(&desk.acme, "tents.test");
    let garden = desk.bench.site(&desk.acme, "garden.test");
    desk.bench.separate_clients(&desk.acme, true).await;
    let ines = || by_address("ines@example.com");
    desk.add(entry(desk.boats, ines(), EntryReason::Complaint))
        .await;
    assert_eq!(desk.reasons(tents, "ines@example.com").await, []);
    let dead = by_address("dead@example.com");
    desk.add(entry(desk.boats, dead, EntryReason::HardBounce))
        .await;
    let bounced = [BlockReason::HardBounce];
    assert_eq!(desk.reasons(tents, "dead@example.com").await, bounced);
    let theirs = desk.add(entry(tents, ines(), EntryReason::Complaint)).await;
    assert!(theirs.is_new, "the other client does not count here");

    desk.bench.separate_clients(&desk.acme, false).await;
    let said = [BlockReason::Complaint];
    let causes = desk.rows(&desk.acme).await;
    let causes = causes
        .iter()
        .filter(|row| row.reason == EntryReason::Complaint.into());
    let causes: Vec<&block::Model> = causes.collect();
    assert_eq!(causes.len(), 2, "each keeps its project and its date");
    assert_eq!(desk.owner_lifts(causes[0].id).await, Ok(None));
    for project in [desk.boats, tents, garden] {
        assert_eq!(desk.reasons(project, "ines@example.com").await, said);
    }
    let gone = desk.owner_lifts(causes[1].id).await;
    assert!(gone.expect("an answer").is_some());
    for project in [desk.boats, tents, garden] {
        assert_eq!(desk.reasons(project, "ines@example.com").await, []);
    }
}

#[tokio::test]
async fn a_company_nobody_can_mean_is_refused_by_name() {
    let desk = Desk::new().await;
    let tents = desk.bench.site(&desk.acme, "www.tents.test");
    let company = |project, domain: &str, level| AddEntry {
        level,
        ..entry(
            project,
            EntryFor::Company(domain.to_owned()),
            EntryReason::Manual,
        )
    };
    let [all, one] = [Level::Workspace, Level::Project];
    let provider = "gmail.com belongs to millions of people. Add single addresses.";
    let own = "This is your own domain. Test mails could not reach you.";
    let table = [
        (desk.boats, "gmail.com", one, "whole_provider", provider),
        (desk.boats, "boats.test", one, "own_company", own),
        (desk.boats, "tents.test", all, "own_company", own),
        (tents, "tents.test", one, "own_company", own),
    ];
    for (project, domain, level, code, sentence) in table {
        let refused = desk.try_to_add(company(project, domain, level)).await;
        let refused = refused.expect("an answer").expect_err("refused");
        assert_eq!(
            (refused.status, &*refused.code, &*refused.message),
            (409, code, sentence),
            "{domain}"
        );
    }
    let of_a_piece = ImportEntries {
        project: desk.boats,
        key: "first".to_owned(),
        origin: ImportOrigin::List("Old list".to_owned()),
        entries: vec![ImportedEntry {
            who: EntryFor::Company("gmail.com".to_owned()),
            level: all,
            reason: EntryReason::Manual,
            on: None,
            note: None,
        }],
        actor: Actor::LocalOwner,
    };
    let txn = desk.bench.begin(desk.acme.id).await;
    let call = call_in(&desk.acme);
    let refused = desk.list.import(&call, &txn, of_a_piece).await;
    let refused = refused.expect("an answer").expect_err("refused");
    assert_eq!(refused.code, "whole_provider");
    drop(txn);
    assert_eq!(desk.rows(&desk.acme).await.len(), 0);

    // Another project of the workspace is a company like any other, as long as the entry is for this one alone.
    let theirs = desk.add(company(desk.boats, "tents.test", one)).await;
    assert!(theirs.is_new);
    let theirs = desk.reasons(desk.boats, "ines@tents.test").await;
    assert_eq!(theirs, [BlockReason::Manual]);
    assert_eq!(desk.reasons(tents, "ines@tents.test").await, []);
}

#[tokio::test]
async fn a_letter_goes_to_nobody_who_left_any_audience() {
    let desk = Desk::new().await;
    let ines = by_address("ines@example.com");
    desk.add(entry(desk.boats, ines, EntryReason::NotThisAudience))
        .await;
    let other = AudienceId(Uuid::from_u128(2));
    let tents = desk.bench.site(&desk.acme, "tents.test");
    let asked = async |project, audiences| {
        let who = at("ines@example.com");
        let somebody = Somebody {
            who: Somebody::who(&who),
            known: KnownBy::default(),
        };
        let place = Place { project, audiences };
        let standing = desk
            .list_says(async |list| list.standings(place, vec![(who, somebody)]).await)
            .await;
        let blocks = standing.expect("an answer").remove(0).blocks;
        blocks.iter().map(|one| one.reason).collect::<Vec<_>>()
    };
    let left = [BlockReason::NotThisAudience];
    assert_eq!(asked(desk.boats, Audiences::Every).await, left);
    for audiences in [Audiences::None, Audiences::One(other)] {
        assert_eq!(asked(desk.boats, audiences).await, []);
    }
    assert_eq!(asked(tents, Audiences::Every).await, [], "not theirs");
}
