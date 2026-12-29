// SPDX-License-Identifier: Apache-2.0

use ever_pinler_core::id::SystemIds;
use ever_pinler_core::scope::TenantScope;
use ever_pinler_test_utils::{TEST_NOW, two_workspaces};
use serde_json::json;
use time::Duration;

use super::*;
use crate::tables::tests::{database, first_workspace};

fn sample() -> Post {
    Post {
        id: "one".to_owned(),
        url: "https://example.com/one".to_owned(),
        text: "Public post".to_owned(),
        published: TEST_NOW,
        views: Some(0),
        ..Post::default()
    }
}

async fn start(txn: &TenantTxn, project: Uuid) -> Result<Option<profile::Model>, DbErr> {
    add(txn, &SystemIds, project, "x", "example", None, TEST_NOW).await
}

#[tokio::test]
async fn a_refresh_replaces_the_day_and_post_without_inventing_missing_figures() -> Result<(), DbErr>
{
    let db = database().await;
    let txn = first_workspace(&db).await;
    let project = SystemIds.next();
    let mut account = start(&txn, project).await?.expect("new account");
    let mut item = sample();
    let mut reply = sample();
    reply.id = "two".to_owned();
    reply.published += Duration::SECOND;
    let thread = Some("parent".to_owned());
    account.followers = Some(2);
    record(&txn, &SystemIds, &account, TEST_NOW).await?;
    upsert(&txn, &SystemIds, &account, &item, None, TEST_NOW).await?;
    account.followers = Some(4);
    item.views = Some(7);
    record(&txn, &SystemIds, &account, TEST_NOW).await?;
    upsert(&txn, &SystemIds, &account, &item, None, TEST_NOW).await?;
    upsert(&txn, &SystemIds, &account, &reply, thread.clone(), TEST_NOW).await?;

    let next = TEST_NOW + Duration::DAY;
    account.followers = None;
    record(&txn, &SystemIds, &account, next).await?;
    let days = readings(&txn, project, TEST_NOW.date()).await?;
    assert_eq!(days.len(), 2);
    assert_eq!((days[0].followers, days[1].followers), (Some(4), None));
    assert_eq!(readings(&txn, project, next.date()).await?.len(), 1);
    let list = posts(&txn, project, TEST_NOW).await?;
    assert_eq!(list.len(), 2);
    assert!(list[0].reply);
    assert_eq!(list[0].thread, thread);
    assert_eq!(list[0].views, Some(0));
    assert_eq!(list[1].views, Some(7));
    assert_eq!(list[1].likes, None);
    assert_eq!(
        posts(&txn, project, next).await?,
        [] as [crate::social::tables::post::Model; 0]
    );
    txn.commit().await
}

#[tokio::test]
async fn a_stopped_profile_ends_jobs_and_restoring_it_keeps_its_limits() -> Result<(), DbErr> {
    let db = database().await;
    let txn = first_workspace(&db).await;
    let project = SystemIds.next();
    let account = start(&txn, project).await?.expect("new account");
    assert!(start(&txn, project).await?.is_none());
    record(&txn, &SystemIds, &account, TEST_NOW).await?;
    upsert(&txn, &SystemIds, &account, &sample(), None, TEST_NOW).await?;
    let mut row = lock(&txn, account.id).await?.expect("active");
    row.last_attempt = Some(TEST_NOW);
    row.active = false;
    row.progress = json!({"page": 2});
    save(&txn, row).await?;

    assert!(lock(&txn, account.id).await?.is_none());
    assert!(profile(&txn, account.id).await?.is_none());
    assert_eq!(active_ids(&txn).await?, [] as [uuid::Uuid; 0]);
    assert_eq!(
        profiles(&txn, project).await?,
        [] as [crate::social::tables::profile::Model; 0]
    );
    assert_eq!(
        posts(&txn, project, TEST_NOW).await?,
        [] as [crate::social::tables::post::Model; 0]
    );
    assert_eq!(
        readings(&txn, project, TEST_NOW.date()).await?,
        [] as [crate::social::tables::reading::Model; 0]
    );

    let brand = Some("Sample".to_owned());
    let restored = add(
        &txn,
        &SystemIds,
        project,
        "x",
        "example",
        brand.clone(),
        TEST_NOW,
    )
    .await?
    .expect("restored");
    assert_eq!(restored.id, account.id);
    assert_eq!(restored.competitor, brand);
    assert_eq!(restored.last_attempt, Some(TEST_NOW));
    assert_eq!(restored.progress, json!({"page": 2}));
    assert_eq!(posts(&txn, project, TEST_NOW).await?.len(), 1);
    assert_eq!(readings(&txn, project, TEST_NOW.date()).await?.len(), 1);
    txn.commit().await
}

#[tokio::test]
async fn the_same_handle_in_another_project_or_workspace_has_no_access_to_history()
-> Result<(), DbErr> {
    let db = database().await;
    let txn = first_workspace(&db).await;
    let project = SystemIds.next();
    let other = SystemIds.next();
    let account = start(&txn, project).await?.expect("new account");
    record(&txn, &SystemIds, &account, TEST_NOW).await?;
    upsert(&txn, &SystemIds, &account, &sample(), None, TEST_NOW).await?;
    assert!(start(&txn, other).await?.is_some());
    assert_eq!(
        readings(&txn, other, TEST_NOW.date()).await?,
        [] as [crate::social::tables::reading::Model; 0]
    );
    assert_eq!(
        posts(&txn, other, TEST_NOW).await?,
        [] as [crate::social::tables::post::Model; 0]
    );
    set_daily_cents(&txn, &SystemIds, TEST_NOW, 3).await?;
    txn.commit().await?;

    let scope = TenantScope::for_workspace(two_workspaces()[1].id);
    let second = db.app().await.tenant_txn(&scope).await?;
    assert_eq!(daily_cents(&second).await?, 0);
    assert!(profile(&second, account.id).await?.is_none());
    assert!(lock(&second, account.id).await?.is_none());
    assert!(
        record(&second, &SystemIds, &account, TEST_NOW)
            .await
            .is_err()
    );
    assert!(
        upsert(&second, &SystemIds, &account, &sample(), None, TEST_NOW)
            .await
            .is_err()
    );
    assert!(save(&second, account).await.is_err());
    assert!(start(&second, project).await?.is_some());
    assert_eq!(
        readings(&second, project, TEST_NOW.date()).await?,
        [] as [crate::social::tables::reading::Model; 0]
    );
    assert_eq!(
        posts(&second, project, TEST_NOW).await?,
        [] as [crate::social::tables::post::Model; 0]
    );
    second.commit().await
}

#[tokio::test]
async fn only_one_project_takes_the_last_place() -> Result<(), DbErr> {
    let db = database().await;
    let txn = first_workspace(&db).await;
    for _ in 1..MAX_PROFILES {
        assert!(start(&txn, SystemIds.next()).await?.is_some());
    }
    txn.commit().await?;
    let next = async || -> Result<bool, DbErr> {
        let txn = first_workspace(&db).await;
        let added = start(&txn, SystemIds.next()).await?.is_some();
        txn.commit().await?;
        Ok(added)
    };
    let (a, b) = tokio::join!(next(), next());
    assert_ne!(a?, b?);
    let txn = first_workspace(&db).await;
    assert_eq!(
        u64::try_from(active_ids(&txn).await?.len()),
        Ok(MAX_PROFILES)
    );
    txn.commit().await
}

#[tokio::test]
async fn concurrent_calls_share_one_budget_and_the_stop_lasts_until_midnight() -> Result<(), DbErr>
{
    let db = database().await;
    let txn = first_workspace(&db).await;
    assert!(!reserve(&txn, &SystemIds, TEST_NOW, 1).await?);
    set_daily_cents(&txn, &SystemIds, TEST_NOW, 1).await?;
    txn.commit().await?;
    let request = async || -> Result<bool, DbErr> {
        let txn = first_workspace(&db).await;
        let reserved = reserve(&txn, &SystemIds, TEST_NOW, 6_000).await?;
        txn.commit().await?;
        Ok(reserved)
    };
    let (a, b) = tokio::join!(request(), request());
    assert_ne!(a?, b?);
    let txn = first_workspace(&db).await;
    assert!(reserve(&txn, &SystemIds, TEST_NOW, 4_000).await?);
    assert!(!reserve(&txn, &SystemIds, TEST_NOW, 1).await?);
    set_daily_cents(&txn, &SystemIds, TEST_NOW, 2).await?;
    assert!(!reserve(&txn, &SystemIds, TEST_NOW, 10_001).await?);
    halt(&txn, TEST_NOW).await?;
    assert!(!reserve(&txn, &SystemIds, TEST_NOW, 1).await?);
    let next = TEST_NOW + Duration::DAY;
    assert!(reserve(&txn, &SystemIds, next, 20_000).await?);
    assert!(!reserve(&txn, &SystemIds, TEST_NOW, 1).await?);
    txn.commit().await
}
