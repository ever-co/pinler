// SPDX-License-Identifier: Apache-2.0
//! The two reports, as the old app asked and read them.

use ever_pinler_core::contract::Failure;
use ever_pinler_plugin_research_google::Google;
use ever_pinler_supplier_evidence::testing::{
    OldCall, OldEnd, differences, golden_plans, plan_differences,
};
use serde_json::{Value, json};

use crate::support::{
    account, answers, call, old_runs, page, provider, request, rows, run, short_account, token,
    week,
};

const PLANS: &str = include_str!("../../../../../tests/golden/extensions/plan.json");

#[tokio::test]
async fn they_ask_and_answer_what_the_old_app_did() {
    for (google, count) in [(Google::SearchConsole, 6), (Google::Analytics, 8)] {
        let calls = old_runs(google);
        assert_eq!(calls.len(), count, "{}", google.stored_id());
        assert_eq!(differences(&google, &calls).await, Vec::<String>::new());

        let is_answered = |old: &&OldCall| matches!(old.end, OldEnd::Result(_));
        for mut planted in calls.iter().filter(is_answered).cloned() {
            if let OldEnd::Result(result) = &mut planted.end {
                result["observations"][0]["details"]["property"] = json!("another");
            }
            let found = differences(&google, &[planted]).await;
            assert_eq!(found.len(), 1, "a planted difference: {found:?}");
        }
    }
}

#[tokio::test]
async fn they_plan_nothing_to_pay_as_the_old_app_did() {
    for google in Google::ALL {
        let plans = golden_plans(PLANS, google.stored_id());
        assert_eq!(plans.len(), 1);
        assert_eq!(
            plan_differences(&google, &plans).await,
            Vec::<String>::new()
        );
    }
}

/// The pages of a report with this many rows, and the count of calls it takes.
#[tokio::test]
async fn a_report_ends_with_its_first_page_that_is_not_full() {
    for google in Google::ALL {
        for (all, calls) in [(0, 1), (1, 1), (499, 1), (500, 2), (501, 2), (4_999, 10)] {
            let mut pages = vec![token()];
            for first in (0..=all).step_by(500) {
                pages.push(page(&rows(google, first, 500.min(all - first))));
            }
            let supplier = answers(&pages);
            let found = run(google, &account(google), &supplier).await;
            let found = found.expect("a report").observations;
            assert_eq!(found.len() as u64, all, "{}", google.stored_id());
            assert!(found.iter().all(|one| one.kind != "collection-limit"));
            assert_eq!(supplier.asked().len(), calls + 1, "{all} rows");
        }
        let full = (0..10).map(|number| page(&rows(google, number * 500, 500)));
        let pages: Vec<Value> = std::iter::once(token()).chain(full).collect();
        let supplier = answers(&pages);
        let found = run(google, &account(google), &supplier).await;
        let found = found.expect("a report").observations;
        assert_eq!(found.len(), 5_001);
        assert_eq!(found[5_000].kind, "collection-limit");
        assert_eq!(supplier.asked().len(), 11);
    }
}

#[tokio::test]
async fn a_sign_in_that_lasts_comes_before_a_token() {
    let google = Google::Analytics;
    let mut both = account(google);
    both.extend(short_account(google));
    both.insert("accessToken".to_owned(), "an-old-token".to_owned());
    let supplier = answers(&[token(), page(&[])]);
    run(google, &both, &supplier).await.expect("a report");
    let asked = supplier.asked();
    assert_eq!(asked.len(), 2);
    let bearer = |at: usize| {
        let headers = asked[at].headers.iter();
        let mut headers = headers.filter(|(name, _)| name == "authorization");
        headers.next().map(|(_, value)| value.as_str())
    };
    assert_eq!(bearer(0), None);
    assert_eq!(bearer(1), Some("Bearer made-up-token"));

    let supplier = answers(&[page(&[])]);
    let short = short_account(google);
    run(google, &short, &supplier).await.expect("a report");
    assert_eq!(supplier.asked().len(), 1, "the token is there already");
}

/// Google says what it refused, and that can hold a token. The failure holds neither its words nor the account.
#[tokio::test]
async fn a_refusal_tells_nothing_of_the_account() {
    let refused = |status: u16| json!({ "status": status, "text": "made-up-token made-up-refresh made-up-secret" });
    for google in Google::ALL {
        for (given, kind, log) in [
            (
                vec![refused(400)],
                Failure::Halt,
                "Google authorization returned HTTP 400.",
            ),
            (
                vec![refused(503)],
                Failure::Retry,
                "Google authorization returned HTTP 503.",
            ),
            (
                vec![json!({ "status": 200, "json": { "token_type": "Bearer" } })],
                Failure::Permanent,
                "Google did not return an access token.",
            ),
            (
                vec![token(), refused(401)],
                Failure::Halt,
                "Google reporting returned HTTP 401.",
            ),
            (
                vec![token(), refused(500)],
                Failure::Retry,
                "Google reporting returned HTTP 500.",
            ),
            (
                vec![token(), page(&rows(google, 0, 500)), refused(403)],
                Failure::Halt,
                "Google reporting returned HTTP 403.",
            ),
        ] {
            let supplier = answers(&given);
            let error = run(google, &account(google), &supplier).await;
            let error = error.expect_err("a refusal");
            assert_eq!(error.kind, kind, "{log}");
            assert!(error.log.starts_with(log), "{}", error.log);
            assert!(!format!("{error:?}").contains("made-up"), "{error:?}");
            assert_eq!(supplier.asked().len(), given.len(), "{log}");
        }
    }
}

#[tokio::test]
async fn nothing_is_asked_a_second_time_when_the_connection_drops() {
    for google in Google::ALL {
        for before in [vec![], vec![token()]] {
            let mut given = before.clone();
            given.push(json!({ "reason": "connection_closed" }));
            let supplier = answers(&given);
            let lost = run(google, &account(google), &supplier).await;
            let lost = lost.expect_err("no answer");
            assert_eq!(lost.code, "outcome_unknown");
            assert_eq!(supplier.asked().len(), given.len());
        }
    }
}

#[tokio::test]
async fn a_run_that_cannot_be_right_asks_nobody() {
    let supplier = answers(&[]);
    for google in Google::ALL {
        let reversed = json!({ "startDate": "2026-01-02", "endDate": "2026-01-01" });
        let provider = provider(google, &account(google), &supplier);
        for (input, log) in [
            (reversed, "The end date must follow the start date."),
            (
                json!({ "startDate": "2026-01-02" }),
                "Start date (YYYY-MM-DD) and End date (YYYY-MM-DD) must be filled in.",
            ),
            (
                json!({ "startDate": "2026-01-02", "endDate": "2026-12-11" }),
                "The end date must not be after today.",
            ),
        ] {
            let refused = provider.run(&call(), request(google, &input)).await;
            assert_eq!(refused.expect_err("a refusal").log, log);
        }
        let today = json!({ "startDate": "2026-12-10", "endDate": "2026-12-10" });
        let planned = provider.plan(&call(), request(google, &today)).await;
        planned.expect("a plan up to today");
        let to_come = json!({ "startDate": "2026-12-11", "endDate": "2026-12-11" });
        let planned = provider.plan(&call(), request(google, &to_come)).await;
        assert_eq!(planned.expect_err("a refusal").code, "invalid_input");
        let mut other = request(google, &week());
        other.project.domain = "other.example".to_owned();
        let refused = provider.run(&call(), other).await;
        assert_eq!(
            refused.expect_err("a refusal").log,
            "The selected property is not configured for this tenant and project domain."
        );
        let mut unknown = request(google, &week());
        unknown.operation = "horoscope".to_owned();
        let planned = provider.plan(&call(), unknown.clone()).await;
        let planned = planned.expect_err("no such offer").person;
        assert_eq!(planned.as_deref(), Some("Unknown research operation."));
        let refused = provider.run(&call(), unknown).await;
        assert_eq!(refused.expect_err("a refusal").code, "unknown_operation");
    }
    assert_eq!(supplier.asked().len(), 0);
}

/// The site is one below the domain of the property. Its rows are read, and nothing of a neighbour.
#[tokio::test]
async fn rows_of_another_site_or_without_a_page_are_left_out() {
    let row = |page: &str| json!({ "keys": ["shoes", page], "clicks": 1.0, "ctr": 0.5 });
    let sent = [
        row("https://www.example.com/a"),
        row("https://myexample.com/"),
        row("javascript:alert(1)"),
        json!({ "clicks": 3 }),
        json!({ "keys": "https://example.com/" }),
        json!("no row"),
        json!({ "keys": [7, "https://example.com/b"], "clicks": "3" }),
    ];
    let supplier = answers(&[page(&sent)]);
    let google = Google::SearchConsole;
    let found = run(google, &short_account(google), &supplier).await;
    let found = serde_json::to_value(found.expect("a report")).expect("JSON");
    let period = json!({
        "property": "sc-domain:example.com",
        "startDate": "2026-01-01",
        "endDate": "2026-01-07",
    });
    let mut with_ctr = period.clone();
    with_ctr["ctr"] = json!(0.5);
    let expected = json!([
        {
            "kind": "search-clicks",
            "label": "shoes",
            "value": 1,
            "url": "https://www.example.com/a",
            "details": with_ctr,
        },
        {
            "kind": "search-clicks",
            "label": "",
            "value": null,
            "url": "https://example.com/b",
            "details": period,
        },
    ]);
    assert_eq!(found["observations"], expected);
}

/// The old app said none of this, and its recorded reports need none of it.
#[tokio::test]
async fn figures_google_estimated_or_has_not_finished_say_so() {
    let google = Google::Analytics;
    let mut first = page(&rows(google, 0, 500));
    first["json"]["metadata"] = json!({ "subjectToThresholding": true });
    let mut last = page(&rows(google, 500, 1));
    let sampling = json!({ "samplesReadCount": "250", "samplingSpaceSize": "1000" });
    last["json"]["metadata"] = json!({ "samplingMetadatas": [sampling] });
    let supplier = answers(&[token(), first, last]);
    let today = "2026-12-10";
    let input = json!({ "startDate": today, "endDate": today });
    let provider = provider(google, &account(google), &supplier);
    let found = provider.run(&call(), request(google, &input)).await;
    let found = found.expect("a report").observations;
    let remarks = found[501..].iter().map(|one| {
        let value = json!(one.value);
        let details = json!(one.details);
        assert_eq!(details, json!({ "startDate": today, "endDate": today }));
        (one.kind.as_str(), one.label.as_str(), value)
    });
    assert_eq!(
        remarks.collect::<Vec<_>>(),
        [
            (
                "sampled-figures",
                "Percent of the visits Google estimated these figures from",
                json!(25)
            ),
            (
                "rows-left-out",
                "Google may have left out rows about few visitors or put them together",
                Value::Null
            ),
            (
                "open-days",
                "Days Google may not have finished counting",
                json!(1)
            ),
        ]
    );
}

/// The page of a run shows its empty state when nothing was observed, so nothing but remarks is no report.
#[tokio::test]
async fn a_report_without_a_row_has_no_remark() {
    for google in Google::ALL {
        let mut nothing = page(&[]);
        nothing["json"]["metadata"] = json!({ "subjectToThresholding": true });
        let supplier = answers(&[token(), nothing]);
        let today = "2026-12-10";
        let input = json!({ "startDate": today, "endDate": today });
        let provider = provider(google, &account(google), &supplier);
        let found = provider.run(&call(), request(google, &input)).await;
        assert_eq!(found.expect("a report").observations, []);
    }
}
