// SPDX-License-Identifier: Apache-2.0
//! A talk always ends: a method that repeats itself is stopped, and one that never comes to an end too. Both refusals
//! carry a sentence for a person.
#![expect(clippy::expect_used, reason = "a test stops where it fails")]

use std::sync::atomic::{AtomicUsize, Ordering};

use ever_pinler_core::async_trait;
use ever_pinler_core::contract::{Answer, Call, CallError, Nothing};
use ever_pinler_destination_api::{
    Answering, CheckAsked, DestinationMethod, Handoff, HandoffAsked, MOST_QUESTIONS, Question,
    Receipt, ReceiptAsked, Refused, Reply, SendAsked, Serves, Standing, Stands, Step, Talk,
    TargetAsked, TargetRead, not_named,
};
use ever_pinler_submissions_api::ListingTerms;
use ever_pinler_test_utils::{call_in, two_workspaces};
use serde_json::json;

/// A method that asks and asks, the same each time or something new.
struct NeverDone {
    repeats: bool,
    ends_after: usize,
}

#[async_trait]
impl DestinationMethod for NeverDone {
    async fn describe(&self, _: &Call, _: Nothing) -> Answer<Serves> {
        Err(not_asked())
    }

    async fn read_target(&self, _: &Call, _: TargetAsked) -> Answer<Step<TargetRead>> {
        Err(not_asked())
    }

    async fn receipt(&self, _: &Call, _: ReceiptAsked) -> Answer<Result<Receipt, Refused>> {
        Err(not_asked())
    }

    async fn handoff(&self, _: &Call, _: HandoffAsked) -> Answer<Handoff> {
        Err(not_asked())
    }

    async fn find_sent(&self, _: &Call, _: SendAsked) -> Answer<Step<Option<Receipt>>> {
        Err(not_asked())
    }

    async fn send(&self, _: &Call, _: SendAsked) -> Answer<Step<Receipt>> {
        Err(not_asked())
    }

    async fn check(&self, _: &Call, asked: CheckAsked) -> Answer<Step<Standing>> {
        let so_far = asked.heard.len();
        if so_far == self.ends_after {
            return Ok(Step::Done(Standing::at(Stands::Waiting)));
        }
        let page = if self.repeats { 0 } else { so_far };
        let url = format!("https://shelf.test/{page}");
        Ok(Step::Ask(Question::Get { url }))
    }
}

fn not_asked() -> CallError {
    CallError::permanent("not_asked", "this test does not ask for it")
}

/// Answers everything, and counts.
#[derive(Default)]
struct Willing {
    answered: AtomicUsize,
    refuses: bool,
}

#[async_trait]
impl Answering for Willing {
    async fn answer(&self, question: &Question) -> Answer<Reply> {
        self.answered.fetch_add(1, Ordering::Relaxed);
        if self.refuses {
            return Err(not_named(question));
        }
        Ok(Ok(json!({ "status": 200, "body": "" })))
    }
}

fn entry() -> CheckAsked {
    let change = json!({
        "destinationId": "directory:shelf",
        "destinationRevision": 1,
        "method": "web-form",
        "automation": "prepared",
        "checklist": [],
    });
    CheckAsked {
        change: serde_json::from_value(change).expect("a change"),
        receipt: Receipt {
            kind: "listing".to_owned(),
            url: "https://shelf.test/entries/1".to_owned(),
            number: None,
        },
        site: Some("https://shelf.test".to_owned()),
        product: Some(ListingTerms {
            name: "Acme".to_owned(),
            terms: vec!["Acme".to_owned()],
            addresses: Vec::new(),
        }),
        heard: Vec::new(),
    }
}

async fn check(method: &NeverDone, answers: &Willing) -> Answer<Standing> {
    let [workspace, _] = two_workspaces();
    let call = call_in(&workspace);
    Talk::new(method, &call, answers).check(&entry()).await
}

#[tokio::test]
async fn a_method_that_asks_the_same_thing_twice_is_stopped() {
    let answers = Willing::default();
    let method = NeverDone {
        repeats: true,
        ends_after: usize::MAX,
    };
    let error = check(&method, &answers).await.expect_err("a refusal");
    assert_eq!(error.code, "asked_twice");
    let sentence = error.person.expect("a sentence");
    assert!(sentence.contains("the same thing twice"), "{sentence}");
    assert_eq!(answers.answered.into_inner(), 1);
}

#[tokio::test]
async fn a_method_that_never_ends_is_stopped() {
    let answers = Willing::default();
    let method = NeverDone {
        repeats: false,
        ends_after: usize::MAX,
    };
    let error = check(&method, &answers).await.expect_err("a refusal");
    assert_eq!(error.code, "too_many_questions");
    let sentence = error.person.expect("a sentence");
    assert!(sentence.contains(&MOST_QUESTIONS.to_string()), "{sentence}");
    assert_eq!(answers.answered.into_inner(), MOST_QUESTIONS);
}

#[tokio::test]
async fn the_last_question_is_still_answered() {
    let answers = Willing::default();
    let method = NeverDone {
        repeats: false,
        ends_after: MOST_QUESTIONS,
    };
    let standing = check(&method, &answers).await.expect("a standing");
    assert_eq!(standing.stands, Stands::Waiting);
}

#[tokio::test]
async fn a_question_the_method_may_not_ask_ends_the_talk() {
    let answers = Willing {
        refuses: true,
        ..Willing::default()
    };
    let method = NeverDone {
        repeats: false,
        ends_after: usize::MAX,
    };
    let error = check(&method, &answers).await.expect_err("a refusal");
    assert_eq!(error.code, "not_named");
    assert!(error.person.is_some(), "a sentence");
    assert_eq!(answers.answered.into_inner(), 1);
}
