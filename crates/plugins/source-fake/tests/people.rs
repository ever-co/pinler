// SPDX-License-Identifier: Apache-2.0
//! The fake says who took part in a repository as every host does, and the client asks only where the account may write.

mod bench;

use std::sync::Arc;

use bench::FakeBench;
use ever_pinler_core::contract::{Answer, Contract};
use ever_pinler_plugin_source_fake::{FakeHost, Next, SAMPLE_LOGIN, SAMPLE_UPSTREAM};
use ever_pinler_source_control_api::testing::people::people;
use ever_pinler_source_control_api::{Around, AroundPage, Part, SourceClient, SourceControl};
use ever_pinler_test_utils::{call_in, two_workspaces};
use time::OffsetDateTime;

/// Asks through the client, as a module does.
async fn first_page(host: &FakeHost, repository: &str) -> Answer<Option<AroundPage>> {
    let source: Arc<dyn SourceControl> = Arc::new(host.clone());
    let client = SourceClient::new(<dyn SourceControl as Contract>::settled(source));
    let [workspace, _] = two_workspaces();
    let asked = Around {
        repository: repository.to_owned(),
        parts: vec![Part::Issue, Part::Change],
        since: OffsetDateTime::UNIX_EPOCH,
        cursor: Some("2".to_owned()),
    };
    client.people_around(&call_in(&workspace), asked).await
}

#[tokio::test]
async fn the_fake_says_who_took_part_as_every_host_does() {
    people(&FakeBench(FakeHost::sample())).await;
}

#[tokio::test]
async fn a_repository_the_account_may_not_write_to_is_not_asked_about() {
    let host = FakeHost::sample();
    let answer = first_page(&host, SAMPLE_UPSTREAM).await;
    assert_eq!(answer, Ok(None), "a list of somebody else");
    assert_eq!(host.asked(), ["repository"], "nobody was asked for");

    let absent = first_page(&host, "ada-example/not-there").await;
    assert_eq!(absent, Ok(None));
    assert_eq!(host.asked(), ["repository", "repository"]);
}

#[tokio::test]
async fn a_repository_of_the_account_says_who_took_part() {
    let host = FakeHost::sample();
    let mine = format!("{SAMPLE_LOGIN}/salon-kit");
    host.add_repository(&mine, "main", &[("README.md", "# Salon kit")]);
    host.add_people_of_the_sample(&mine);
    let page = first_page(&host, &mine).await.expect("an answer");
    let page = page.expect("a repository of the account");
    let who: Vec<&str> = page.people.iter().map(|one| one.login.as_str()).collect();
    assert_eq!(who, ["grace-example"]);
    assert_eq!(
        page.people[0].record,
        format!("https://github.test/{mine}/issues/2")
    );
    assert_eq!(page.cursor.as_deref(), Some("4"));
    let limit = page.limit.expect("the limit of the host");
    assert_eq!((limit.left, limit.of), (4_998, 5_000));
    assert_eq!(host.asked(), ["repository", "people-around"]);
}

#[tokio::test]
async fn a_right_that_cannot_be_read_asks_for_nobody() {
    let host = FakeHost::sample();
    host.then(Next::Status(500));
    let answer = first_page(&host, SAMPLE_UPSTREAM).await;
    assert!(answer.is_err(), "{answer:?}");
    assert_eq!(host.asked(), ["repository"]);
}
