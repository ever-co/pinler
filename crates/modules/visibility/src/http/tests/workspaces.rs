// SPDX-License-Identifier: Apache-2.0
//! The statements of the comments, the cited pages, the notes of names and the pages to ask, as the database gets them:
//! each names the workspace itself and leaves nothing to the row policy alone.

use std::collections::BTreeMap;

use ever_pinler_core::id::SystemIds;
use ever_pinler_core::scope::TenantScope;
use ever_pinler_test_utils::{TEST_NOW, two_workspaces};
use time::Duration;

use super::{server, the_brand};
use crate::domain::caps::day_of;
use crate::domain::cited_page::Reading;
use crate::store::citing::{links_of, named_in};
use crate::store::comments::{ANSWER, PROMPT, Wanted, comment_of, comments, questions};
use crate::store::names_seen::{first_days, note, noted_since};
use crate::store::notices::told_within;
use crate::store::pages::{
    DuePage, due, forget_uncited, is_answered_from, is_cited, keep, read_from, readings,
};
use crate::tables::kinds::NoticeKind;

#[tokio::test]
async fn the_statements_of_comments_and_cited_pages_name_the_workspace() {
    let server = server().await;
    let brand = server.brand_company(the_brand()).await;
    let (app, statements) = server.database.app_naming_workspaces().await;
    let scope = TenantScope::for_workspace(two_workspaces()[0].id);
    let txn = app.tenant_txn(&scope).await.expect("a transaction");
    let (project, prompt) = (server.project, server.setup.prompt);
    let start = TEST_NOW - Duration::days(30);

    let wanted = Wanted {
        project,
        kind: Some(PROMPT),
        subject: Some(prompt),
        open: true,
        after: Some((TEST_NOW, prompt)),
        most: 5,
    };
    comments(&txn, &wanted).await.expect("the comments");
    comment_of(&txn, project, prompt).await.expect("a comment");
    let subjects = [(PROMPT.to_owned(), prompt), (ANSWER.to_owned(), prompt)];
    questions(&txn, project, &subjects)
        .await
        .expect("the questions");

    read_from(&txn, start).await.expect("a number of pages");
    is_answered_from(&txn, start).await.expect("an answer");
    due(&txn, start, 5).await.expect("the pages to read");
    let page = DuePage {
        project_id: project,
        page_key: "example.com/menu".to_owned(),
        url: "https://example.com/menu".to_owned(),
    };
    is_cited(&txn, &page).await.expect("whether it is cited");
    keep(&txn, &SystemIds, &page, Reading::Gone, TEST_NOW)
        .await
        .expect("the page is kept");
    readings(&txn, project, vec![page.page_key])
        .await
        .expect("the readings");
    forget_uncited(&txn, Some(project))
        .await
        .expect("one project");
    forget_uncited(&txn, None).await.expect("every project");

    let names = BTreeMap::from([("cedar suite".to_owned(), day_of(TEST_NOW))]);
    let keys: Vec<String> = names.keys().cloned().collect();
    note(&txn, &SystemIds, project, names, TEST_NOW)
        .await
        .expect("a note");
    noted_since(&txn, project).await.expect("a first day");
    first_days(&txn, project, keys).await.expect("the days");

    named_in(&txn, &[prompt], &[brand])
        .await
        .expect("the names");
    links_of(&txn, &[prompt]).await.expect("the pages");
    told_within(&txn, project, NoticeKind::Week, start..TEST_NOW)
        .await
        .expect("a number of notices");

    assert_eq!(statements.left_out(), Vec::<String>::new());
}
