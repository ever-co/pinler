// SPDX-License-Identifier: Apache-2.0
//! What whoever comes second reads when two people or agents change the same thing at once, in the old sentences.

use ever_pinler_core::problem::Problem;
use ever_pinler_core::scope::TenantScope;
use sea_orm::ActiveValue::Set;
use uuid::Uuid;

use super::*;
use crate::adding::was_faster;
use crate::articles::{NewArticle, NextVersion, NotSaved, create, decide, save};
use crate::checks::Checks;
use crate::drafts::Draft;
use crate::headlines::{self, NotKept};
use crate::http::{headlines as of_headlines, settings as of_settings};
use crate::submitting::{headline_changed, not_saved};
use crate::tables::headline;
use crate::tables::kinds::{ArticleOrigin, HeadlineState};

fn told(problem: Problem) -> (u16, String) {
    (problem.status, problem.message)
}

#[test]
fn whoever_comes_second_reads_what_happened() {
    for (problem, sentence) in [
        (
            of_settings::changed_meanwhile(),
            "The settings changed while they were saved. Save them again.",
        ),
        (
            of_headlines::not_kept(NotKept::ChangedMeanwhile),
            "The headline changed meanwhile. Read it again.",
        ),
        (
            headline_changed(),
            "The headline changed meanwhile. Read it again.",
        ),
        (
            not_saved(NotSaved::SecondArticle),
            "This headline already has an article. Edit the article instead.",
        ),
        (
            not_saved(NotSaved::SlugTaken),
            "Another article already uses this slug.",
        ),
        (
            not_saved(NotSaved::ChangedMeanwhile),
            "The article changed meanwhile. Read it again.",
        ),
    ] {
        assert_eq!(told(problem), (409, sentence.to_owned()));
    }
    let skipped = was_faster("Price a haircut".to_owned());
    let sentence = "Another request added the same headline or slug meanwhile.";
    assert_eq!(skipped.refusal.reason, sentence);
}

fn text(markdown: &str) -> Draft {
    Draft {
        title: "Price a haircut".to_owned(),
        slug: "price-a-haircut".to_owned(),
        meta_description: String::new(),
        markdown: markdown.to_owned(),
        sources: Vec::new(),
        cover: None,
        tool: None,
    }
}

fn next(markdown: &str, id: u128) -> NextVersion {
    NextVersion {
        version: Uuid::from_u128(id),
        draft: text(markdown),
        checks: Checks::default(),
        origin: ArticleOrigin::Manual,
        approved_at: None,
    }
}

#[tokio::test]
async fn a_change_lands_only_on_what_was_read() {
    let plan = plan().await;
    let added = json!({ "headlines": [{ "headline": "Price a haircut" }] });
    let added = plan.done(Method::POST, "headlines", Some(added)).await;
    let id = added["inserted"][0]["id"].as_str().expect("an id");
    let id = Uuid::parse_str(id).expect("an id");
    let cx = plan.server.host.context(&ContentModule);
    let txn = cx.txn(&TenantScope::of(&plan.person)).await;
    let txn = txn.expect("a transaction");
    let new = |article, version| NewArticle {
        id: Uuid::from_u128(article),
        version: Uuid::from_u128(version),
        project: plan.project,
        headline: id,
        language: "en".to_owned(),
        draft: text("One."),
        checks: Checks::default(),
        origin: ArticleOrigin::Agent,
    };
    let first = create(&txn, new(1, 2), TEST_NOW).await.expect("a write");
    let first = first.expect("kept");
    let second = save(&txn, &first, next("Two.", 3), TEST_NOW).await;
    let second = second.expect("a write").expect("kept");
    assert_eq!((second.revision, second.markdown.as_str()), (2, "Two."));

    let late = save(&txn, &first, next("Three.", 4), TEST_NOW).await;
    let late = late.expect("a write").map(|row| row.revision);
    assert_eq!(late, Err(NotSaved::ChangedMeanwhile));
    let approved = decide(&txn, &first, &Checks::default(), TEST_NOW).await;
    let approved = approved.expect("a write").map(|row| row.revision);
    assert_eq!(
        approved,
        Err(NotSaved::ChangedMeanwhile),
        "of an older text"
    );

    let read = headlines::find(&txn, plan.project, id).await;
    let read = read.expect("a read").expect("the headline");
    let decline = || headline::ActiveModel {
        state: Set(HeadlineState::Declined),
        ..Default::default()
    };
    let declined = headlines::change(&txn, &read, decline(), TEST_NOW).await;
    declined.expect("a write").expect("kept");
    let late = headlines::change(&txn, &read, decline(), TEST_NOW).await;
    let late = late.expect("a write").map(|row| row.id);
    assert_eq!(late, Err(NotKept::ChangedMeanwhile));

    // The last one: the transaction ends with the refusal of the table.
    let twice = create(&txn, new(5, 6), TEST_NOW).await.expect("an answer");
    assert_eq!(twice.map(|row| row.id), Err(NotSaved::SecondArticle));
}
