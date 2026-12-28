// SPDX-License-Identifier: Apache-2.0
//! What the suite of the contract cannot set up: somebody who was removed, somebody made up, and a full question.

use ever_pinler_people_api::{AskKnownBy, KnownBy, WhoIs};

use super::*;

const ADA: &str = "ada@example.com";

fn by_address(text: &str) -> WhoIs {
    WhoIs::Address(Address::parse(text).expect("an address"))
}

async fn known_by(bench: &ModuleBench, project: ProjectId, who: Vec<WhoIs>) -> Vec<KnownBy> {
    let call = call_in(&two_workspaces()[0]);
    let people = bench.people();
    let known = people.known_by(&call, AskKnownBy { project, who }).await;
    known.expect("an answer")
}

/// Changes a column of everybody.
async fn set(bench: &ModuleBench, column: person::Column, value: Expr) {
    let txn = bench.begin(two_workspaces()[0].id).await;
    let changed = person::Entity::update_many().col_expr(column, value);
    changed.exec(txn.conn()).await.expect("changed");
    bench.keep(txn).await;
}

#[tokio::test]
async fn somebody_who_was_removed_is_still_known_by_every_name() {
    let bench = ModuleBench::new(Role::Runtime).await;
    let boats = a_project();
    let ada = bench.person(with_address(boats, ADA)).await;
    let ada = ada.expect("a person").contact;
    let asked = vec![WhoIs::Contact(ada.id), by_address(ADA)];
    let before = known_by(&bench, boats, asked.clone()).await;
    assert!(before.iter().all(|one| one.contact == Some(ada.id)));
    set(&bench, person::Column::RemovedAt, Expr::value(TEST_NOW)).await;
    assert_eq!(bench.known(boats, ADA).await, None);
    assert_eq!(known_by(&bench, boats, asked).await, before);
}

#[tokio::test]
async fn somebody_made_up_is_said_to_be() {
    let bench = ModuleBench::new(Role::Runtime).await;
    let boats = a_project();
    bench.person(with_address(boats, ADA)).await.expect("Ada");
    let known = known_by(&bench, boats, vec![by_address(ADA)]).await;
    assert!(!known[0].example);
    set(&bench, person::Column::Example, Expr::value(true)).await;
    let known = known_by(&bench, boats, vec![by_address(ADA)]).await;
    assert!(known[0].example);
}

#[tokio::test]
async fn a_full_question_finds_the_few_who_are_known() {
    let bench = ModuleBench::new(Role::Runtime).await;
    let boats = a_project();
    let nobody_yet = known_by(&bench, boats, vec![by_address(ADA)]).await;
    assert_eq!(nobody_yet, [KnownBy::nobody(&by_address(ADA))]);
    let address = |count: usize| format!("person-{count}@example.com");
    let mut ids = Vec::new();
    for count in [0, 250, MAX_PEOPLE - 1] {
        let person = bench.person(with_address(boats, &address(count))).await;
        ids.push((count, person.expect("a person").contact.id));
    }
    let asked = (0..MAX_PEOPLE).map(|count| by_address(&address(count)));
    let known = known_by(&bench, boats, asked.collect()).await;
    assert_eq!(known.len(), MAX_PEOPLE);
    let found = known.iter().enumerate();
    let found = found.filter_map(|(count, one)| Some((count, one.contact?)));
    assert_eq!(found.collect::<Vec<_>>(), ids);
}
