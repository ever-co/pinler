// SPDX-License-Identifier: Apache-2.0
//! The fake reads its months from the file, keeps what it was asked and gives a reservation back with its transaction.

use ever_pinler_core::contract::Nothing;
use ever_pinler_test_utils::{FakeTransaction, call_in, two_workspaces};
use ever_pinler_usage_api::testing::FakeUsage;
use ever_pinler_usage_api::{MonthView, Reserve, Usage};

#[tokio::test]
async fn the_month_comes_from_the_file() {
    let usage = FakeUsage::sample().expect("the sample");
    let [acme, birch] = two_workspaces();
    let own = usage
        .month(&call_in(&acme), Nothing {})
        .await
        .expect("an answer");
    assert_eq!(own, MonthView::of("2026-03", 3, 4, Some(10)));
    let other = usage
        .month(&call_in(&birch), Nothing {})
        .await
        .expect("an answer");
    assert_eq!(other, MonthView::of("2026-03", 0, 0, Some(100)));
    let asked = usage.asked();
    assert_eq!(
        asked,
        [format!("month {}", acme.id), format!("month {}", birch.id)]
    );
}

#[tokio::test]
async fn a_reservation_fits_under_the_limit_or_counts_nothing() {
    let usage = FakeUsage::sample().expect("the sample");
    let [acme, _] = two_workspaces();
    let call = call_in(&acme);

    let kept = FakeTransaction::begin();
    let fits = usage.reserve(&call, &kept, Reserve { units: 3 }).await;
    assert!(fits.expect("an answer"), "7 and 3 fit under 10");
    kept.keep();
    let full = FakeTransaction::begin();
    let refused = usage.reserve(&call, &full, Reserve { units: 1 }).await;
    assert!(!refused.expect("an answer"), "10 and 1 do not fit");
    let month = usage.month(&call, Nothing {}).await.expect("an answer");
    assert_eq!(month, MonthView::of("2026-03", 4, 6, Some(10)));
    assert_eq!(month.remaining, Some(0));

    let wrong = usage.reserve(&call, &full, Reserve { units: 0 }).await;
    assert_eq!(wrong.expect_err("no unit").code, "out_of_range");
}

#[tokio::test]
async fn an_undone_transaction_gives_the_units_back() {
    let usage = FakeUsage::sample().expect("the sample");
    let [_, birch] = two_workspaces();
    let call = call_in(&birch);
    let undone = FakeTransaction::begin();
    let fits = usage.reserve(&call, &undone, Reserve { units: 40 }).await;
    assert!(fits.expect("an answer"));
    undone.undo();
    let month = usage.month(&call, Nothing {}).await.expect("an answer");
    assert_eq!(month, MonthView::of("2026-03", 0, 0, Some(100)));
}

#[test]
fn a_file_that_is_no_description_is_refused() {
    let refused = FakeUsage::from_file(r#"{ "month": "2026-03", "colour": "red" }"#);
    assert!(refused.is_err());
}
