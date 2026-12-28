// SPDX-License-Identifier: Apache-2.0
//! What to do next, on a fixed set of rows with one case for each kind, worked out by hand.
//!
//! The newest settled day is 2026-03-01, so the range is 2026-02-02 to 2026-03-01 and the periods before it start on
//! 2026-01-05, 2025-12-08 and 2025-11-10. The project kept days from 2025-11-15 on.

use axum::http::{Method, StatusCode};
use ever_pinler_core::id::{IdGenerator as _, SystemIds};
use ever_pinler_core::scope::TenantScope;
use ever_pinler_test_utils::{TEST_NOW, two_workspaces};
use sea_orm::ActiveValue::Set;
use sea_orm::entity::prelude::*;
use serde_json::{Value, json};
use time::Date;
use time::macros::date;

use super::tests::{COVERING, SOURCE, Server, sample_server};
use crate::tables::days::{day_state, search_day};
use crate::tables::kinds::{Data, DayState};

/// Day, query, page, clicks, impressions and position.
type Row = (Date, &'static str, &'static str, i32, i32, f64);

const SHOES: &str = "https://example.com/shoes";
const SALE: &str = "https://example.com/sale";
const BOOTS: &str = "https://example.com/boots";
pub(super) const GUIDE: &str = "https://example.com/guide";
const OLD: &str = "https://example.com/old";

const ROWS: [Row; 11] = [
    (date!(2026 - 02 - 10), "red boots", BOOTS, 1, 400, 8.0),
    (date!(2025 - 12 - 20), "red boots", BOOTS, 0, 5, 40.0),
    (
        date!(2026 - 02 - 10),
        "example shoes",
        SHOES,
        10,
        1_000,
        2.0,
    ),
    (date!(2026 - 02 - 11), "example shoes", SALE, 2, 300, 5.0),
    (date!(2025 - 12 - 20), "example shoes", SHOES, 0, 5, 40.0),
    (date!(2026 - 01 - 20), "shoe guide", GUIDE, 30, 300, 3.0),
    (date!(2026 - 02 - 20), "shoe guide", GUIDE, 20, 300, 3.0),
    (date!(2026 - 02 - 15), "boots sale", BOOTS, 0, 25, 30.0),
    (date!(2025 - 11 - 20), "old shoes", OLD, 40, 400, 4.0),
    (date!(2025 - 12 - 20), "old shoes", OLD, 30, 400, 4.0),
    (date!(2026 - 01 - 20), "old shoes", OLD, 20, 400, 4.0),
];

/// The last row of the page that decays, in the range.
const OLD_NOW: Row = (date!(2026 - 02 - 20), "old shoes", OLD, 10, 400, 4.0);

async fn filled() -> Server {
    filled_with(sample_server().await).await
}

/// The rows and days of the set in the server's database.
pub(super) async fn filled_with(server: Server) -> Server {
    let rows: Vec<Row> = ROWS.into_iter().chain([OLD_NOW]).collect();
    with_rows(server, &rows).await
}

/// These rows in the server's database, with 2025-11-15 and 2026-03-01 settled.
async fn with_rows(server: Server, rows: &[Row]) -> Server {
    let (status, made) = server.connect(SOURCE, COVERING).await;
    assert_eq!(status, StatusCode::OK, "{made}");
    let connection: Uuid = made["id"]
        .as_str()
        .and_then(|id| id.parse().ok())
        .expect("an id");
    let workspace = two_workspaces()[0].id;
    let app = server.database.app().await;
    let txn = app
        .tenant_txn(&TenantScope::for_workspace(workspace))
        .await
        .expect("a transaction");
    for &(day, query, page, clicks, impressions, position) in rows {
        search_day::ActiveModel {
            id: Set(SystemIds.next()),
            project_id: Set(server.project),
            connection_id: Set(connection),
            day: Set(day),
            search_type: Set("web".to_owned()),
            query: Set(query.to_owned()),
            page: Set(page.to_owned()),
            country: Set("USA".to_owned()),
            device: Set("desktop".to_owned()),
            clicks: Set(i64::from(clicks)),
            impressions: Set(i64::from(impressions)),
            position_sum: Set(position * f64::from(impressions)),
            workspace_id: Set(workspace.uuid()),
            created_at: Set(TEST_NOW),
            updated_at: Set(TEST_NOW),
        }
        .insert(txn.conn())
        .await
        .expect("a row");
    }
    for day in [date!(2025 - 11 - 15), date!(2026 - 03 - 01)] {
        day_state::ActiveModel {
            id: Set(SystemIds.next()),
            connection_id: Set(connection),
            data: Set(Data::Search),
            day: Set(day),
            state: Set(DayState::Read),
            settled: Set(true),
            row_count: Set(1),
            attempts: Set(1),
            read_at: Set(Some(TEST_NOW)),
            reason: Set(None),
            workspace_id: Set(workspace.uuid()),
            created_at: Set(TEST_NOW),
            updated_at: Set(TEST_NOW),
        }
        .insert(txn.conn())
        .await
        .expect("a day");
    }
    txn.commit().await.expect("kept");
    server
}

fn kind<'a>(answer: &'a Value, name: &str) -> &'a Value {
    let kinds = answer["kinds"].as_array().expect("kinds");
    let found = kinds.iter().find(|kind| kind["kind"] == name);
    found.expect("the kind")
}

fn named(row: &Value) -> &Value {
    if row["query"].is_null() {
        &row["page"]
    } else {
        &row["query"]
    }
}

fn names(kind: &Value) -> Vec<&Value> {
    kind["rows"]
        .as_array()
        .expect("rows")
        .iter()
        .map(named)
        .collect()
}

#[tokio::test]
async fn one_case_for_each_kind_with_its_gain_and_advice() {
    let server = filled().await;
    let (status, answer) = server
        .send(Method::GET, "/search/opportunities", None)
        .await;
    assert_eq!(status, StatusCode::OK, "{answer}");
    assert_eq!(
        (&answer["from"], &answer["to"]),
        (&json!("2026-02-02"), &json!("2026-03-01"))
    );
    assert_eq!(answer["curve"], "starting");

    let almost = kind(&answer, "almost_there");
    assert_eq!(names(almost), [&json!("red boots"), &json!("old shoes")]);
    assert_eq!(almost["rows"][0]["gain"], 23, "400 * (6% - 0.25%)");
    assert_eq!(
        almost["advice"],
        "Improve the page that ranks for this query."
    );

    let low = kind(&answer, "low_click_rate");
    assert_eq!(
        low["total"], 5,
        "three pages and two queries; the old page at 2.5% is over half of 4%"
    );
    assert_eq!(names(low)[..2], [&json!(SHOES), &json!("example shoes")]);
    assert_eq!(low["rows"][0]["gain"], 80, "1,000 * (9% - 1%)");
    assert_eq!(
        low["rows"][1]["gain"], 66,
        "1,300 * 6% - 12 at position 2.7"
    );

    let two = kind(&answer, "two_pages");
    assert_eq!(names(two), [&json!("example shoes")]);
    let pages =
        json!([{ "page": SHOES, "impressions": 1_000 }, { "page": SALE, "impressions": 300 }]);
    assert_eq!(
        (&two["rows"][0]["pages"], &two["rows"][0]["switches"]),
        (&pages, &json!(1))
    );

    let losing = kind(&answer, "losing_clicks");
    assert_eq!(
        names(losing),
        [&json!(GUIDE), &json!(OLD)],
        "the old bounds: 20 before, 70 percent kept"
    );
    assert_eq!(
        (
            &losing["rows"][0]["clicksBefore"],
            &losing["rows"][0]["measures"]["clicks"]
        ),
        (&json!(30), &json!(20))
    );

    let new = kind(&answer, "new_query");
    assert_eq!(
        names(new),
        [&json!("boots sale")],
        "the others were seen before the range"
    );

    let decaying = kind(&answer, "decaying");
    assert_eq!(names(decaying), [&json!(OLD)]);
    assert_eq!(decaying["rows"][0]["periods"], json!([40, 30, 20, 10]));
}

#[tokio::test]
async fn one_kind_can_be_asked_and_wrong_asks_are_refused() {
    let server = filled().await;
    let (_, answer) = server
        .send(Method::GET, "/search/opportunities?kind=decaying", None)
        .await;
    let kinds: Vec<&Value> = answer["kinds"]
        .as_array()
        .expect("kinds")
        .iter()
        .map(|kind| &kind["kind"])
        .collect();
    assert_eq!(kinds, [&json!("decaying")]);
    let (_, limited) = server
        .send(
            Method::GET,
            "/search/opportunities?kind=low_click_rate&limit=1",
            None,
        )
        .await;
    let low = kind(&limited, "low_click_rate");
    assert_eq!(
        (low["rows"].as_array().map(Vec::len), &low["total"]),
        (Some(1), &json!(5))
    );
    let (status, refused) = server
        .send(Method::GET, "/search/opportunities?kind=thin", None)
        .await;
    let sentence =
        "Choose almost_there, low_click_rate, two_pages, losing_clicks, new_query or decaying.";
    assert_eq!(
        (status, &refused["message"]),
        (StatusCode::UNPROCESSABLE_ENTITY, &json!(sentence))
    );
    let (status, _) = server
        .send(Method::GET, "/search/opportunities?limit=0", None)
        .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
}

const TIPS: &str = "https://example.com/tips";

/// Ten queries without the brand on one day of the range, one at each of the first ten positions, each with 1,000
/// impressions and a click rate of 11 minus its position, in percent; and a brand query at the third position that
/// clicks far better and does not count.
fn ten_positions() -> Vec<Row> {
    const QUERIES: [&str; 10] = [
        "running tips one",
        "running tips two",
        "running tips three",
        "running tips four",
        "running tips five",
        "running tips six",
        "running tips seven",
        "running tips eight",
        "running tips nine",
        "running tips ten",
    ];
    let day = date!(2026 - 02 - 25);
    let mut rows: Vec<Row> = (1..=10)
        .zip(QUERIES)
        .map(|(position, query)| {
            let clicks = 10 * (11 - position);
            (day, query, TIPS, clicks, 1_000, f64::from(position))
        })
        .collect();
    rows.push((day, "example running", TIPS, 900, 1_000, 3.0));
    rows
}

async fn gain_at_seven(rows: &[Row]) -> (Value, Value) {
    let server = with_rows(sample_server().await, rows).await;
    let path = "/search/opportunities?kind=almost_there";
    let (status, answer) = server.send(Method::GET, path, None).await;
    assert_eq!(status, StatusCode::OK, "{answer}");
    let almost = kind(&answer, "almost_there");
    let rows = almost["rows"].as_array().expect("rows");
    let seventh = rows.iter().find(|row| row["query"] == "running tips seven");
    let gain = seventh.expect("the query at the seventh position")["gain"].clone();
    (answer["curve"].clone(), gain)
}

#[tokio::test]
async fn a_project_with_1000_impressions_at_each_of_ten_positions_uses_its_own_curve() {
    let rows = ten_positions();
    assert_eq!(
        gain_at_seven(&rows).await,
        (json!("own"), json!(40)),
        "1,000 * (8% - 4%): 80 clicks of 1,000 at the third position, the brand query left out"
    );

    let without_the_tenth: Vec<Row> = rows
        .into_iter()
        .filter(|row| row.1 != "running tips ten")
        .collect();
    assert_eq!(
        gain_at_seven(&without_the_tenth).await,
        (json!("starting"), json!(20)),
        "1,000 * (6% - 4%) from the starting table"
    );
}
