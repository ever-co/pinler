// SPDX-License-Identifier: Apache-2.0
//! What a sign-up leaves: the membership, the record, what `people` hears and what the others are told.

use std::collections::BTreeMap;

use ever_pinler_core::record::RecordRef;
use ever_pinler_people_api::{FactValue, Profile};
use ever_pinler_subscribers_api::Join;
use time::Duration;

use super::*;
use crate::tables::kinds::StoredOutcome;

struct Desk {
    bench: ModuleBench,
    acme: Workspace,
    project: ProjectId,
    news: AudienceId,
    text: ConsentTextId,
}

impl Desk {
    async fn new() -> Self {
        let bench = ModuleBench::watched().await;
        let [acme, _] = two_workspaces();
        let project = Bench::add_project(&bench, &acme).await;
        let news = Bench::add_audience(&bench, &acme, project, "Product news").await;
        let english = Language::parse("en").expect("a language");
        let text = bench.approve_text(&acme, news, english, "Yes, send me the news.");
        let text = text.await;
        Self {
            bench,
            acme,
            project,
            news,
            text,
        }
    }

    /// Ines ticks the box of a form.
    fn ines(&self, key: &str) -> Join {
        Join {
            key: key.to_owned(),
            project: self.project,
            audience: self.news,
            address: Address::parse("ines@acme.example").expect("an address"),
            first_name: Some("Ines".to_owned()),
            last_name: Some("Vogel".to_owned()),
            language: Language::parse("en").expect("a language"),
            evidence: SignupEvidence {
                record: RecordRef::read(&format!("forms:form:{}", Uuid::from_u128(5)))
                    .expect("a record"),
                version: 2,
                agreed: Agreed::Tick {
                    text: self.text,
                    set_at_start: false,
                },
                country: Some("DE".to_owned()),
                visit: Visit {
                    ip: Some([192, 0, 2, 7].into()),
                    user_agent: Some("Test browser".to_owned()),
                    page: Some("https://acme.example/news?mail=ines@acme.example".to_owned()),
                },
                marks: BTreeMap::new(),
                came_from: None,
            },
            at: TEST_NOW,
            actor: Actor::Module(ModuleId::from_static("forms")),
        }
    }

    async fn join(&self, join: Join) {
        let txn = self.bench.txn(&self.acme).await;
        let call = call_in(&self.acme);
        let taken = self.bench.signup().join(&call, &txn, join).await;
        taken.expect("an answer").expect("taken");
        txn.commit().await.expect("kept");
    }

    /// Everybody joins without a mail from now on.
    async fn at_once(&self) {
        let single = |row: &mut audience::ActiveModel| row.opt_in = Set(OptIn::Single);
        self.bench.change(&self.acme, self.news, single).await;
    }

    async fn outcomes(&self) -> Vec<Option<StoredOutcome>> {
        let record = self.bench.record(&self.acme, self.news).await;
        record.into_iter().map(|(row, _)| row.outcome).collect()
    }

    async fn states(&self) -> Vec<StoredState> {
        let members = self.bench.members(&self.acme, self.news).await;
        members.into_iter().map(|row| row.state).collect()
    }

    /// The person with the address of the form.
    async fn contact(&self) -> Contact {
        let project = self.project;
        self.bench
            .somebody(&self.acme, project, "ines@acme.example")
            .await
    }

    async fn status(&self) -> Vec<FactValue> {
        let contact = self.contact().await.id;
        let read = self.bench.facts(&self.acme, self.project, contact).await;
        let facts = read.into_iter().flat_map(|one| one.facts);
        facts.map(|fact| fact.fact.value).collect()
    }
}

#[tokio::test]
async fn somebody_new_waits_until_they_confirm() {
    let desk = Desk::new().await;
    desk.join(desk.ines("form:1")).await;
    let members = desk.bench.members(&desk.acme, desk.news).await;
    let [ines] = members.as_slice() else {
        panic!("one membership and not {}", members.len());
    };
    assert_eq!(ines.state, StoredState::Pending);
    assert_eq!(ines.list_address.as_deref(), Some("ines@acme.example"));
    assert_eq!(ines.list_name.as_deref(), Some("Ines Vogel"));
    assert_eq!(ines.source_site.as_deref(), Some("acme.example"));
    assert_eq!(ines.first_subscribed_at, None);
    let record = desk.bench.record(&desk.acme, desk.news).await;
    let [(event, details)] = record.as_slice() else {
        panic!("one row and not {}", record.len());
    };
    let said = (event.kind, event.outcome, event.state);
    let expected = (
        ConsentKind::Signup,
        Some(StoredOutcome::CreatedPending),
        Some(StoredState::Pending),
    );
    assert_eq!(said, expected);
    assert_eq!(event.text_id, Some(desk.text.uuid()));
    assert_eq!(event.membership_id, Some(ines.id));
    let details = details.as_ref().expect("the visit");
    let page = (details.page_host.as_deref(), details.page_path.as_deref());
    assert_eq!(page, (Some("acme.example"), Some("/news")), "no query");
    assert_eq!(details.submitted, json!({}), "all of it was new");
    let told = desk.bench.told();
    let received = json!({
        "contactId": ines.contact_id,
        "projectId": desk.project,
        "audienceId": desk.news,
        "membershipId": ines.id,
        "outcome": "created-pending",
    });
    assert_eq!(told, [("signup.received.v1".to_owned(), received)]);
    let status = FactValue::Choice("pending".to_owned());
    assert_eq!(desk.status().await, [status]);
}

#[tokio::test]
async fn an_audience_without_a_mail_takes_whoever_saw_the_text() {
    let desk = Desk::new().await;
    desk.at_once().await;
    desk.join(desk.ines("form:1")).await;
    assert_eq!(desk.states().await, [StoredState::Subscribed]);
    let events = desk.bench.events();
    assert_eq!(events, ["signup.received.v1"], "nobody confirmed anything");
    let mut by_default = desk.ines("form:2");
    by_default.address = Address::parse("tom@acme.example").expect("an address");
    by_default.evidence.agreed = Agreed::Tick {
        text: desk.text,
        set_at_start: true,
    };
    desk.join(by_default.clone()).await;
    by_default.key = "form:3".to_owned();
    by_default.address = Address::parse("sam@acme.example").expect("an address");
    by_default.evidence.agreed = Agreed::Button { text: None };
    desk.join(by_default).await;
    let expected = [
        StoredState::Subscribed,
        StoredState::Pending,
        StoredState::Pending,
    ];
    assert_eq!(
        desk.states().await,
        expected,
        "a tick that was set is no yes"
    );
}

#[tokio::test]
async fn a_stranger_rewrites_nobody() {
    let desk = Desk::new().await;
    desk.join(desk.ines("form:1")).await;
    let again = Join {
        first_name: Some("Hacker".to_owned()),
        last_name: None,
        language: Language::parse("de").expect("a language"),
        ..desk.ines("form:2")
    };
    desk.join(again).await;
    let Profile {
        first_name, locale, ..
    } = desk.contact().await.profile;
    let kept = (first_name.as_deref(), locale.as_deref());
    assert_eq!(kept, (Some("Ines"), Some("en")));
    let members = desk.bench.members(&desk.acme, desk.news).await;
    assert_eq!(members.len(), 1);
    assert_eq!(members[0].language.as_deref(), Some("en"));
    let record = desk.bench.record(&desk.acme, desk.news).await;
    let details = record[1].1.as_ref().expect("the visit");
    assert_eq!(details.submitted, json!({ "first_name": "Hacker" }));
    let expected = [
        Some(StoredOutcome::CreatedPending),
        Some(StoredOutcome::AlreadyPending),
    ];
    assert_eq!(desk.outcomes().await, expected);
}

#[tokio::test]
async fn whoever_nobody_writes_to_gets_no_membership() {
    let desk = Desk::new().await;
    let ines = desk.contact().await;
    desk.bench.list.add(ines.id, BlockReason::HardBounce);
    desk.join(desk.ines("form:1")).await;
    assert_eq!(desk.states().await, []);
    assert_eq!(desk.outcomes().await, [Some(StoredOutcome::Suppressed)]);
    assert_eq!(desk.status().await, []);
    let (_, received) = desk.bench.told().remove(0);
    assert_eq!(received["outcome"], "suppressed");
    assert_eq!(received["membershipId"], Value::Null);

    desk.bench.list.clear();
    desk.join(desk.ines("form:2")).await;
    assert_eq!(desk.states().await, [StoredState::Pending]);
}

#[tokio::test]
async fn whoever_left_confirms_that_they_are_back() {
    let desk = Desk::new().await;
    desk.at_once().await;
    desk.join(desk.ines("form:1")).await;
    let [ines] = <[_; 1]>::try_from(desk.bench.members(&desk.acme, desk.news).await)
        .expect("one membership");
    let mut left = ines.clone();
    members::moves(&mut left, StoredState::Unsubscribed, TEST_NOW);
    let txn = desk.bench.txn(&desk.acme).await;
    let left = left.into_active_model().reset_all();
    left.update(txn.conn()).await.expect("they left");
    txn.commit().await.expect("kept");

    let older = Join {
        at: TEST_NOW - Duration::HOUR,
        ..desk.ines("form:2")
    };
    desk.join(older).await;
    assert_eq!(desk.states().await, [StoredState::Unsubscribed], "older");
    let german = Join {
        language: Language::parse("de").expect("a language"),
        ..desk.ines("form:3")
    };
    desk.join(german).await;
    let members = desk.bench.members(&desk.acme, desk.news).await;
    assert_eq!((members.len(), members[0].id), (1, ines.id));
    assert_eq!(members[0].state, StoredState::Pending, "never at once");
    assert_eq!(members[0].language.as_deref(), Some("de"));
    let back = Some(StoredOutcome::PreviouslyUnsubscribed);
    let expected = [Some(StoredOutcome::CreatedSubscribed), back, back];
    assert_eq!(desk.outcomes().await, expected);
}

#[tokio::test]
async fn an_address_nobody_keeps_is_taken_and_forgotten() {
    let desk = Desk::new().await;
    let strange = Join {
        address: Address::parse("inès@acme.example").expect("letters beyond ASCII"),
        ..desk.ines("form:1")
    };
    desk.join(strange.clone()).await;
    desk.join(strange).await;
    assert_eq!(desk.states().await, []);
    assert_eq!(desk.outcomes().await, []);
    assert_eq!(desk.bench.events(), Vec::<String>::new());
}

#[tokio::test]
async fn a_name_that_is_none_keeps_nobody_out() {
    let desk = Desk::new().await;
    let long = "x".repeat(250);
    let join = Join {
        first_name: Some(long),
        last_name: Some("  ".to_owned()),
        ..desk.ines("form:1")
    };
    desk.join(join).await;
    assert_eq!(desk.states().await, [StoredState::Pending]);
    assert_eq!(desk.contact().await.profile.name(), None);
}

#[tokio::test]
async fn nobody_is_taken_while_the_list_is_away() {
    let desk = Desk::new().await;
    let host = TestHost::new(desk.bench.db.clone())
        .offer::<dyn Contacts>(Arc::new(desk.bench.people.clone()))
        .offer::<dyn Facts>(Arc::new(desk.bench.people.clone()));
    let signup = host.service::<dyn SubscriberSignup>(&SubscribersModule);
    let txn = desk.bench.txn(&desk.acme).await;
    let call = call_in(&desk.acme);
    let taken = signup.join(&call, &txn, desk.ines("form:1")).await;
    let refused = taken.expect_err("nobody can say whether they may be written to");
    assert_eq!(refused.code, "not_available");
}
