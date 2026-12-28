// SPDX-License-Identifier: Apache-2.0
//! The fake of `content.plan@1` reads its plans from the file, puts each headline through its gate, keeps what it was
//! asked and gives its headlines back with an undone transaction.

use ever_pinler_content_api::testing::FakeContent;
use ever_pinler_content_api::{
    ContentPlan, HeadlinesAsked, LONGEST_HEADLINE, NewHeadline, ProjectId, project_not_found,
};
use ever_pinler_test_utils::{CountedIds, FakeTransaction, call_in, two_workspaces};

const PROJECT: ProjectId = ProjectId(CountedIds::nth(0xD001));
const OTHER_PROJECT: ProjectId = ProjectId(CountedIds::nth(0xD002));

fn headline(text: &str) -> NewHeadline {
    NewHeadline {
        headline: text.to_owned(),
        brief: Some("The page lost a third of its clicks in 28 days.".to_owned()),
        query: Some("shoe guide".to_owned()),
    }
}

fn asked(project: ProjectId, texts: &[&str]) -> HeadlinesAsked {
    HeadlinesAsked {
        project,
        headlines: texts.iter().map(|text| headline(text)).collect(),
    }
}

#[tokio::test]
async fn the_gate_takes_new_headlines_and_skips_the_rest_with_their_codes() {
    let content = FakeContent::sample().expect("the sample");
    let [acme, _] = two_workspaces();
    let call = call_in(&acme);
    let too_long = "a".repeat(LONGEST_HEADLINE + 1);
    let texts = [
        "A shoe guide for 2026",
        "How to Pick Running Shoes!",
        "a shoe guide for 2026",
        " ",
        too_long.as_str(),
    ];
    let kept = FakeTransaction::begin();
    let done = content
        .add_headlines(&call, &kept, asked(PROJECT, &texts))
        .await;
    kept.keep();
    let done = done.expect("an answer").expect("the project");
    let added: Vec<(u32, &str)> = done
        .added
        .iter()
        .map(|one| (one.index, one.headline.as_str()))
        .collect();
    assert_eq!(added, [(0, "A shoe guide for 2026")]);
    let skipped: Vec<(u32, &str)> = done
        .skipped
        .iter()
        .map(|one| (one.index, one.code.as_str()))
        .collect();
    let expected = [
        (1, "duplicate-headline"),
        (2, "duplicate-in-request"),
        (3, "empty-headline"),
        (4, "headline-too-long"),
    ];
    assert_eq!(skipped, expected);
    let planned = content.planned(PROJECT);
    assert_eq!(
        planned,
        ["How to pick running shoes", "A shoe guide for 2026"]
    );

    let again = FakeTransaction::begin();
    let repeat = content
        .add_headlines(&call, &again, asked(PROJECT, &texts[..1]))
        .await;
    again.keep();
    let repeat = repeat.expect("an answer").expect("the project");
    assert_eq!(
        (repeat.added.len(), repeat.skipped[0].code.as_str()),
        (0, "duplicate-headline")
    );
}

#[tokio::test]
async fn an_undone_transaction_takes_the_headlines_back_and_other_projects_stay_hidden() {
    let content = FakeContent::sample().expect("the sample");
    let [acme, birch] = two_workspaces();
    let undone = FakeTransaction::begin();
    let done = content
        .add_headlines(
            &call_in(&acme),
            &undone,
            asked(PROJECT, &["Boots for wet days"]),
        )
        .await;
    assert_eq!(
        done.expect("an answer").expect("the project").added.len(),
        1
    );
    undone.undo();
    assert_eq!(content.planned(PROJECT), ["How to pick running shoes"]);

    let other = FakeTransaction::begin();
    let elsewhere = content
        .add_headlines(&call_in(&birch), &other, asked(PROJECT, &["Boots"]))
        .await;
    assert_eq!(elsewhere.expect("an answer"), Err(project_not_found()));
    let own = content
        .add_headlines(&call_in(&birch), &other, asked(OTHER_PROJECT, &["Boots"]))
        .await;
    assert_eq!(own.expect("an answer").expect("the project").added.len(), 1);
    let none = content
        .add_headlines(&call_in(&acme), &other, asked(PROJECT, &[]))
        .await;
    assert_eq!(none.expect_err("refused").code, "invalid_headlines");
    let asked = content.asked();
    assert_eq!(
        asked.len(),
        3,
        "a call refused before the gate is not kept: {asked:?}"
    );
}
