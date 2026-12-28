// SPDX-License-Identifier: Apache-2.0
//! What is written when somebody leaves.

use ever_pinler_people_api::FactValue;
use ever_pinler_subscribers_api::{Withdraw, WithdrawnHow};
use time::Duration;

use super::*;

#[tokio::test]
async fn leaving_is_noted_once_with_its_reason() {
    let bench = ModuleBench::watched().await;
    let [acme, _] = two_workspaces();
    let project = Bench::add_project(&bench, &acme).await;
    let news = Bench::add_audience(&bench, &acme, project, "Product news").await;
    let state = MembershipState::Subscribed;
    let ines = bench.put(&acme, news, 1, state, None).await;
    let at = TEST_NOW + Duration::HOUR;
    let word = Withdraw {
        membership: ines.id,
        at,
        how: WithdrawnHow::Link,
        visit: Some(Visit {
            ip: Some([192, 0, 2, 7].into()),
            user_agent: None,
            page: None,
        }),
        reason: Some("  Too many mails ".to_owned()),
        actor: Actor::LocalOwner,
    };
    for _ in 0..2 {
        let txn = bench.txn(&acme).await;
        let call = call_in(&acme);
        let left = bench.consent().withdraw(&call, &txn, word.clone()).await;
        left.expect("an answer").expect("their membership");
        txn.commit().await.expect("kept");
    }
    let row = bench.members(&acme, news).await.remove(0);
    let now = (row.state, row.unsubscribed_at, row.state_before);
    let before = Some(StoredState::Subscribed);
    assert_eq!(now, (StoredState::Unsubscribed, Some(at), before));
    assert_eq!(row.unsubscribe_reason.as_deref(), Some("Too many mails"));
    let record = bench.record(&acme, news).await;
    assert_eq!(record.len(), 1, "the second word is no news");
    let (event, details) = &record[0];
    assert_eq!(event.kind, ConsentKind::Unsubscribe);
    assert_eq!((event.at, event.method), (at, Some(Method::Link)));
    let details = details.as_ref().expect("the visit");
    assert_eq!(details.ip.as_deref(), Some("192.0.2.7"));
    assert_eq!(details.reason.as_deref(), Some("Too many mails"));
    let left = json!({
        "membershipId": ines.id,
        "contactId": ines.contact,
        "projectId": project,
        "audienceId": news,
        "how": "link",
    });
    let told = [("membership.unsubscribed.v1".to_owned(), left)];
    assert_eq!(bench.told(), told);
    let facts = bench.facts(&acme, project, ines.contact).await;
    let status = &facts[0].facts;
    let left = FactValue::Choice("unsubscribed".to_owned());
    assert!(
        status.iter().any(|fact| fact.fact.value == left),
        "{status:?}"
    );
}
