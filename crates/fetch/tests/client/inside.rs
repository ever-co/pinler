// SPDX-License-Identifier: Apache-2.0
//! Twenty addresses that lead inside a network, each with its reason in `inside.json`. None of them is called.

use std::collections::HashSet;
use std::net::IpAddr;

use ever_pinler_fetch::{AddressKind, Outbound as _, Reason};
use ever_pinler_plugin_api::outbound::{CallOptions, LeadsTo};
use serde::Deserialize;
use url::{Host, Url};

use crate::support::{Names, SETTINGS, client, get, granted};

#[derive(Deserialize)]
struct File {
    addresses: Vec<Inside>,
}

#[derive(Deserialize)]
pub(crate) struct Inside {
    pub(crate) address: String,
    leads_to: Vec<IpAddr>,
    then: Option<Vec<IpAddr>>,
    why: String,
}

impl Inside {
    /// What it leads to when it has to be refused at the latest.
    pub(crate) fn last(&self) -> &[IpAddr] {
        self.then.as_deref().unwrap_or(&self.leads_to)
    }
}

pub(crate) fn twenty() -> Vec<Inside> {
    let file: File = serde_json::from_str(include_str!("inside.json")).expect("the file");
    file.addresses
}

fn is_inside(addresses: &[IpAddr]) -> bool {
    addresses
        .iter()
        .any(|&address| AddressKind::of(address) != AddressKind::Public)
}

#[test]
fn the_file_says_where_each_address_leads() {
    let all = twenty();
    let different: HashSet<_> = all.iter().map(|one| one.address.as_str()).collect();
    assert_eq!(different.len(), 20);
    for one in &all {
        let address: Url = one.address.parse().expect(&one.address);
        let written = match address.host().expect("a host") {
            Host::Ipv4(address) => Some(IpAddr::from(address)),
            Host::Ipv6(address) => Some(address.into()),
            Host::Domain(name) => {
                assert!(name.ends_with(".inside.example"), "{name}");
                None
            }
        };
        if let Some(written) = written {
            assert_eq!(one.leads_to, [written], "{}", one.address);
        }
        assert_eq!(
            is_inside(&one.leads_to),
            one.then.is_none(),
            "{}",
            one.address
        );
        assert!(is_inside(one.last()), "{}", one.address);
        assert!(one.why.ends_with('.'), "{}", one.address);
    }
}

#[tokio::test]
async fn twenty_addresses_that_lead_inside_are_refused() {
    for one in twenty() {
        let address: Url = one.address.parse().expect("an address");
        let name = address.host_str().expect("a host");
        let known: Vec<_> = one.last().iter().map(ToString::to_string).collect();
        let known = known.join(" ");
        let names = Names::of(&[(name, &[known.as_str()])]);
        let refused = client(SETTINGS, names).send(get(&one.address)).await;
        let refused = refused.expect_err(&one.address);
        assert_eq!(
            refused.reason,
            Reason::AddressNotPublic,
            "{}: {}",
            one.address,
            one.why
        );
    }
}

/// Whoever saves such an address learns it at once, all but the one whose name moves later.
#[tokio::test]
async fn looking_up_an_address_refuses_the_same_ones_and_calls_nobody() {
    for one in twenty() {
        let address: Url = one.address.parse().expect("an address");
        let name = address.host_str().expect("a host");
        let known: Vec<_> = one.leads_to.iter().map(ToString::to_string).collect();
        let known = known.join(" ");
        let names = Names::of(&[(name, &[known.as_str()])]);
        let options = CallOptions::default();
        let looked = client(SETTINGS, names).look_up(&address, &options).await;
        let looked = looked.map_err(|refused| refused.reason);
        let expected = if one.then.is_some() {
            Ok(LeadsTo::Public)
        } else {
            Err(Reason::AddressNotPublic)
        };
        assert_eq!(looked, expected, "{}: {}", one.address, one.why);
    }
}

#[tokio::test]
async fn an_address_the_operator_opened_says_that_it_is_inside() {
    let names = Names::of(&[
        ("hooks.inside.example", &["10.0.0.8"]),
        ("hooks.example.com", &["1.1.1.1"]),
    ]);
    let client = client(SETTINGS, names);
    let options = granted("*hooks.inside.example *hooks.example.com");
    let look = |address: &str| {
        let address: Url = address.parse().expect("an address");
        let (client, options) = (&client, &options);
        async move { client.look_up(&address, options).await }
    };
    let inside = look("http://hooks.inside.example:8080/in").await;
    assert_eq!(inside, Ok(LeadsTo::OwnNetwork));
    let public = look("https://hooks.example.com/in").await;
    assert_eq!(public, Ok(LeadsTo::Public));
    let elsewhere = look("https://elsewhere.example.com/in").await;
    let elsewhere = elsewhere.expect_err("not granted");
    assert_eq!(elsewhere.reason, Reason::HostNotGranted);
}
