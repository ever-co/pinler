// SPDX-License-Identifier: Apache-2.0
//! The fall of clicks on fixed weeks: 14 settled days ending 2026-03-01, clicks each day as the case says.

use ever_pinler_core::id::{IdGenerator as _, SystemIds};
use ever_pinler_core::scope::TenantScope;
use ever_pinler_module_api::testing::TestHost;
use ever_pinler_site_source_api::Day;
use ever_pinler_test_utils::{TEST_NOW, two_workspaces};
use sea_orm::ActiveValue::Set;
use sea_orm::entity::prelude::*;
use serde_json::{Value, json};

use super::tell_if_fell;
use crate::SiteDataModule;
use crate::tables::days::{day_state, search_total};
use crate::tables::kinds::{Data, DayState};
use crate::tables::tests::{Row, a_connection, database, first_workspace};

/// The events told for one connection whose 14 days, the oldest first, had these clicks; a day of `None` was not read.
async fn told(clicks: [Option<i64>; 14]) -> Vec<Value> {
    let database = database().await;
    let (app, _statements) = database.app_naming_workspaces().await;
    let host = TestHost::new(app);
    let cx = host.context(&SiteDataModule);
    let txn = first_workspace(&database).await;
    let row = Row::of(&txn, SystemIds.next(), SystemIds.next());
    let connection = a_connection(&row)
        .insert(txn.conn())
        .await
        .expect("a connection");
    let last = Day::parse("2026-03-01").expect("a day");
    for (back, clicks) in (0..14_u32).rev().zip(clicks) {
        let Some(clicks) = clicks else {
            continue;
        };
        let day = last.minus(back).0;
        day_state::ActiveModel {
            id: Set(SystemIds.next()),
            connection_id: Set(row.connection),
            data: Set(Data::Search),
            day: Set(day),
            state: Set(DayState::Read),
            settled: Set(true),
            row_count: Set(1),
            attempts: Set(1),
            read_at: Set(Some(TEST_NOW)),
            reason: Set(None),
            workspace_id: Set(row.workspace),
            created_at: Set(TEST_NOW),
            updated_at: Set(TEST_NOW),
        }
        .insert(txn.conn())
        .await
        .expect("a day");
        for (search_type, clicks) in [("web", clicks), ("image", 1_000)] {
            search_total::ActiveModel {
                id: Set(SystemIds.next()),
                project_id: Set(row.project),
                connection_id: Set(row.connection),
                day: Set(day),
                search_type: Set(search_type.to_owned()),
                country: Set("USA".to_owned()),
                device: Set("mobile".to_owned()),
                clicks: Set(clicks),
                impressions: Set(10_000),
                position_sum: Set(50_000.0),
                workspace_id: Set(row.workspace),
                created_at: Set(TEST_NOW),
                updated_at: Set(TEST_NOW),
            }
            .insert(txn.conn())
            .await
            .expect("a total");
        }
    }
    let scope = TenantScope::for_workspace(two_workspaces()[0].id);
    tell_if_fell(&cx, &txn, &scope, &connection)
        .await
        .expect("checked");
    txn.commit().await.expect("kept");
    let events = host.events();
    let fell = events
        .iter()
        .filter(|event| event.event_type.as_str() == "site-data.clicks.fell.v1");
    fell.map(|event| event.data.clone()).collect()
}

/// 7 days of `before` clicks each, then 7 of `after`.
fn weeks_of(before: i64, after: i64) -> [Option<i64>; 14] {
    let mut days = [Some(before); 14];
    for day in &mut days[7..] {
        *day = Some(after);
    }
    days
}

#[tokio::test]
async fn clicks_that_fell_by_more_than_the_setting_are_told_once() {
    let fell = told(weeks_of(10, 6)).await;
    assert_eq!(fell.len(), 1);
    let expected = json!({
        "from": "2026-02-23",
        "to": "2026-03-01",
        "clicks": 42,
        "clicksBefore": 70,
        "fellPercent": 40,
        "thresholdPercent": 30,
    });
    for (name, value) in expected.as_object().expect("members") {
        assert_eq!(&fell[0][name], value, "{name}; image search is not counted");
    }
}

#[tokio::test]
async fn a_small_fall_an_unread_day_and_few_clicks_are_not_told() {
    assert_eq!(
        told(weeks_of(10, 7)).await,
        Vec::<Value>::new(),
        "30 percent is not more than 30"
    );
    let mut unread = weeks_of(10, 6);
    unread[3] = None;
    assert_eq!(
        told(unread).await,
        Vec::<Value>::new(),
        "a day before was not read"
    );
    assert_eq!(
        told(weeks_of(2, 0)).await,
        Vec::<Value>::new(),
        "14 clicks before"
    );
}
