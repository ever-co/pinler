// SPDX-License-Identifier: Apache-2.0
//! What is never reached, and what is.

use ever_pinler_fetch::{Outbound as _, Reason};
use ever_pinler_plugin_api::outbound::CallOptions;

use crate::support::{Names, SETTINGS, Site, answer, client, client_of, get, granted};

#[tokio::test]
async fn a_connection_goes_to_the_address_that_was_checked() {
    let site = Site::answering(vec![answer("200 OK", "hello")]).await;
    // The second lookup would lead elsewhere, so there must not be one.
    let names = Names::of(&[("cms.test", &["127.0.0.1", "169.254.169.254"])]);
    let client = client(SETTINGS, names.clone());
    let request = get(&format!("http://cms.test:{}/", site.port)).options(granted("*cms.test"));
    let found = client.send(request).await.expect("an answer");
    assert_eq!(found.text(), "hello");
    assert_eq!(names.asked(), ["cms.test"]);
}

#[tokio::test]
async fn every_address_an_answer_leads_to_is_checked_again() {
    for (leads_to, reason) in [
        // The name of the operator leads elsewhere the second time.
        ("http://cms.test/new", Reason::AddressNotPublic),
        ("http://inside.test/", Reason::AddressNotPublic),
        (
            "http://169.254.169.254/latest/meta-data/",
            Reason::HostNotGranted,
        ),
        ("http://other.test/", Reason::HostNotGranted),
        ("file:///etc/passwd", Reason::SchemeNotAllowed),
        ("http://me:made-up@inside.test/", Reason::RequestNotValid),
    ] {
        let first = answer(&format!("302 Found\r\nlocation: {leads_to}"), "");
        let site = Site::answering(vec![first, answer("200 OK", "a secret")]).await;
        let names = Names::of(&[
            ("cms.test", &["127.0.0.1", "100.100.100.200"]),
            ("inside.test", &["127.0.0.1"]),
        ]);
        let client = client(SETTINGS, names);
        let request = get(&format!("http://cms.test:{}/", site.port));
        let request = request.options(granted("*cms.test inside.test"));
        let refused = client.send(request).await.expect_err(leads_to);
        assert_eq!(refused.reason, reason, "{leads_to}: {refused}");
        assert_eq!(site.seen().len(), 1, "{leads_to}");
    }
}

#[tokio::test]
async fn an_address_in_numbers_is_checked_as_well() {
    let client = client(SETTINGS, Names::of(&[]));
    for address in [
        "http://127.0.0.1/",
        "http://2130706433/",
        "http://0x7f.1/",
        "http://[::1]/",
        "http://[::ffff:10.0.0.1]/",
        "http://[fd00:ec2::254]/",
        "https://192.168.1.1/",
    ] {
        let refused = client.send(get(address)).await.expect_err(address);
        assert_eq!(refused.reason, Reason::AddressNotPublic, "{address}");
        let words = "The site must resolve exclusively to public internet addresses.";
        assert!(refused.log.contains(words), "{refused}");
    }
}

#[tokio::test]
async fn one_private_record_among_public_ones_is_enough_to_refuse() {
    let names = Names::of(&[("shop.test", &["1.1.1.1 10.0.0.8"])]);
    let client = client(SETTINGS, names);
    let refused = client.send(get("https://shop.test/")).await;
    let refused = refused.expect_err("one record is private");
    assert_eq!(refused.reason, Reason::AddressNotPublic);
}

#[tokio::test]
async fn a_private_address_is_reached_only_for_a_host_the_operator_named() {
    for (hosts, asks, reached) in [
        (Some("*model.test"), false, true),
        (Some("model.test"), false, false),
        (Some("model.test"), true, false),
        (Some("model.test *other.test"), true, false),
        (None, true, false),
    ] {
        let site = Site::answering(vec![answer("200 OK", "a word")]).await;
        let names = Names::of(&[("model.test", &["127.0.0.1"])]);
        let client = client(SETTINGS, names);
        let options = CallOptions {
            private_network: asks,
            ..hosts.map_or_else(CallOptions::default, granted)
        };
        let request = get(&format!("http://model.test:{}/v1", site.port)).options(options);
        let found = client.send(request).await.map_err(|error| error.reason);
        let refused = found.as_ref().err().copied();
        let expected = (!reached).then_some(Reason::AddressNotPublic);
        assert_eq!(refused, expected, "{hosts:?} {asks}");
        assert_eq!(site.seen().len(), usize::from(reached));
    }
}

#[tokio::test]
async fn an_invented_site_is_served_where_the_test_says() {
    let site = Site::answering(vec![answer("200 OK", "a page")]).await;
    let client = client_of(&format!("shop.test=127.0.0.1:{}", site.port));
    let found = client.send(get("http://shop.test/")).await;
    assert_eq!(found.expect("an answer").text(), "a page");
    assert!(site.seen()[0].contains("host: shop.test\r\n"));

    let unknown = client.send(get("http://blog.test/")).await;
    let unknown = unknown.expect_err("nobody serves it");
    assert_eq!(unknown.reason, Reason::NameNotFound);
    let records = client.text_records("Shop.test").await;
    assert_eq!(records.expect("no records"), Vec::<String>::new());
    let unknown = client.text_records("blog.test").await;
    assert_eq!(unknown.expect_err("no name").reason, Reason::NameNotFound);
}

#[tokio::test]
async fn a_name_of_an_example_is_invented_only_where_a_test_serves_it() {
    let site = Site::answering(vec![answer("200 OK", "a page")]).await;
    let client = client_of(&format!("*.example.org=127.0.0.1:{}", site.port));
    let found = client.send(get("http://blog.example.org/")).await;
    assert_eq!(found.expect("an answer").text(), "a page");
    let records = client.text_records("blog.example.org").await;
    assert_eq!(records.expect("no records"), Vec::<String>::new());
    let elsewhere = client.text_records("example.com").await;
    assert_eq!(elsewhere.expect("records"), ["pinler=example.com"]);
}

#[tokio::test]
async fn text_records_come_from_the_resolver() {
    let client = client(SETTINGS, Names::of(&[]));
    let records = client.text_records("Example.com").await;
    assert_eq!(records.expect("records"), ["pinler=example.com"]);
}
