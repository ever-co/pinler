// SPDX-License-Identifier: Apache-2.0
//! The properties a sign-in reads.
//!
//! Search Console names what a property covers in its own id. Google Analytics does not: a property measures the sites
//! of its web streams, so every property is asked for those. One that measures an app alone has no page to show here and
//! is left out. Every site is a property of its own, `4242/example.com`, also when it is the only one: streams come and
//! go, and an id must mean the same site on every day.

use std::collections::BTreeSet;

use ever_pinler_core::contract::{Answer, CallError};
use ever_pinler_host_rules::{bare_host, is_host_name};
use ever_pinler_plugin_api::outbound::{HttpRequest, Method};
use ever_pinler_site_source_api::{PropertyScope, ScopeKind, SourceProperty};
use ever_pinler_supplier_evidence::values::{object, rows, text};
use futures_util::future::try_join_all;
use url::Url;

use super::GoogleSource;
use super::session::NoAnswer;
use super::words::About;
use crate::property::{is_number, site_id};
use crate::wire::{Failed, Refused, Row, Why, address};
use crate::{ADMIN_HOST, Google};

/// The longest wait for a list.
const LIST_MS: u64 = 12_000;
/// The accounts a page of the list of Google Analytics holds.
const ACCOUNTS_PER_PAGE: u32 = 200;
/// The most pages of that list that name another one.
const MOST_PAGES: usize = 100;
/// The most properties that are asked for their sites. Google answers 600 requests of a person in a minute
/// (`developers.google.com/analytics/devguides/config/admin/v1/quotas`, read on 2026-12-24).
const MOST_ASKED: usize = 500;
/// How many properties are asked at once.
const AT_ONCE: usize = 8;

/// Who may read the figures of a site at Search Console.
const READERS: [&str; 3] = ["siteOwner", "siteFullUser", "siteRestrictedUser"];

const TOO_MANY: &str = "The property inventory exceeded the discovery limit.";

/// A property of Google Analytics as its account lists it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Listed {
    number: String,
    name: String,
}

fn too_many() -> CallError {
    CallError::permanent("too_many_properties", TOO_MANY).person(TOO_MANY)
}

impl GoogleSource {
    /// The sites the sign-in reads at Search Console.
    pub(super) async fn search_properties(&self) -> Answer<Vec<SourceProperty>> {
        let host = Google::SearchConsole.host();
        let url = address(&format!("https://{host}/webmasters/v3/sites"))?;
        let answer = self
            .session
            .ask(HttpRequest::new(Method::Get, url), LIST_MS)
            .await
            .map_err(|no| no.into_call(self.google(), About::Account))?;
        let mut seen = BTreeSet::new();
        let found = rows(answer.get("siteEntry")).filter_map(site);
        Ok(found.filter(|one| seen.insert(one.id.clone())).collect())
    }

    /// Every property of every account the sign-in reads at Google Analytics.
    pub(super) async fn summaries(&self) -> Answer<Vec<Listed>> {
        let mut found = Vec::new();
        let mut numbers = BTreeSet::new();
        let mut tokens = BTreeSet::new();
        let mut next = String::new();
        loop {
            let answer = self
                .session
                .ask(HttpRequest::new(Method::Get, summaries_at(&next)?), LIST_MS)
                .await
                .map_err(|no| no.into_call(self.google(), About::Account))?;
            let accounts = rows(answer.get("accountSummaries"));
            let listed = accounts
                .flat_map(|account| rows(account.get("propertySummaries")))
                .filter_map(listed);
            found.extend(listed.filter(|one| numbers.insert(one.number.clone())));
            text(answer.get("nextPageToken")).clone_into(&mut next);
            if next.is_empty() {
                return Ok(found);
            }
            if tokens.len() >= MOST_PAGES || !tokens.insert(next.clone()) {
                return Err(too_many());
            }
        }
    }

    /// The same with the sites each one measures.
    pub(super) async fn analytics_properties(&self) -> Answer<Vec<SourceProperty>> {
        let listed = self.summaries().await?;
        if listed.len() > MOST_ASKED {
            return Err(too_many());
        }
        let mut found = Vec::new();
        for some in listed.chunks(AT_ONCE) {
            let sites = some.iter().map(|one| self.sites_of(&one.number));
            let sites = try_join_all(sites).await?;
            for (one, hosts) in some.iter().zip(sites) {
                found.extend(of_sites(one, &hosts));
            }
        }
        Ok(found)
    }

    /// The hosts of the web streams of a property, each once. A property the account may not look into has none.
    async fn sites_of(&self, number: &str) -> Answer<Vec<String>> {
        let url = format!(
            "https://{ADMIN_HOST}/v1beta/properties/{number}/dataStreams?pageSize={ACCOUNTS_PER_PAGE}"
        );
        let request = HttpRequest::new(Method::Get, address(&url)?);
        match self.session.ask(request, LIST_MS).await {
            Ok(answer) => Ok(hosts_in(&answer)),
            Err(NoAnswer::Failed(Failed::Refused(Refused {
                why: Why::NotAllowed,
                ..
            }))) => Ok(Vec::new()),
            Err(no) => Err(no.into_call(self.google(), About::Property(number))),
        }
    }
}

fn summaries_at(next: &str) -> Answer<Url> {
    let list = format!("https://{ADMIN_HOST}/v1beta/accountSummaries?pageSize={ACCOUNTS_PER_PAGE}");
    let mut url = address(&list)?;
    if !next.is_empty() {
        url.query_pairs_mut().append_pair("pageToken", next);
    }
    Ok(url)
}

/// A site of Search Console this account may read.
fn site(entry: &Row) -> Option<SourceProperty> {
    let id = text(entry.get("siteUrl"));
    let may_read = READERS.contains(&text(entry.get("permissionLevel")));
    let scope = PropertyScope::search_console(id).filter(|_| may_read)?;
    Some(SourceProperty {
        id: id.to_owned(),
        label: id.to_owned(),
        scope,
    })
}

/// A property of an account, `properties/4242` at Google.
fn listed(summary: &Row) -> Option<Listed> {
    let number = text(summary.get("property")).strip_prefix("properties/")?;
    if !is_number(number) {
        return None;
    }
    let name = text(summary.get("displayName"));
    let name = if name.is_empty() { number } else { name };
    Some(Listed {
        number: number.to_owned(),
        name: name.to_owned(),
    })
}

fn hosts_in(answer: &Row) -> Vec<String> {
    let mut hosts: Vec<String> = Vec::new();
    for stream in rows(answer.get("dataStreams")) {
        let written = text(object(stream.get("webStreamData")).get("defaultUri"));
        let address = Url::parse(written).ok();
        let host = address.as_ref().and_then(Url::host_str);
        let host = bare_host(host.unwrap_or_default());
        if is_host_name(&host) && !hosts.contains(&host) {
            hosts.push(host);
        }
    }
    hosts
}

/// The property once for each site it measures. A project may also stand below that site, as with a domain of Search
/// Console, because the visits are asked for by host.
fn of_sites(one: &Listed, hosts: &[String]) -> Vec<SourceProperty> {
    let is_alone = hosts.len() == 1;
    let property = |host: &String| SourceProperty {
        id: site_id(&one.number, host),
        label: if is_alone {
            one.name.clone()
        } else {
            format!("{} ({host})", one.name)
        },
        scope: PropertyScope {
            kind: ScopeKind::Domain,
            value: host.clone(),
        },
    };
    let well_made = |one: &SourceProperty| one.scope.is_well_made();
    hosts.iter().map(property).filter(well_made).collect()
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use super::*;

    fn row(value: &Value) -> Row {
        value.as_object().expect("an object").clone()
    }

    #[test]
    fn a_property_of_analytics_is_one_for_each_site_it_measures() {
        let streams = json!({ "dataStreams": [
            { "type": "IOS_APP_DATA_STREAM", "iosAppStreamData": { "bundleId": "com.example" } },
            { "type": "WEB_DATA_STREAM", "webStreamData": { "defaultUri": "https://WWW.example.com" } },
            { "type": "WEB_DATA_STREAM", "webStreamData": { "defaultUri": "http://example.com/en" } },
            { "type": "WEB_DATA_STREAM", "webStreamData": { "defaultUri": "https://shop.example.org" } },
            { "type": "WEB_DATA_STREAM", "webStreamData": { "defaultUri": "example.net" } },
            { "type": "WEB_DATA_STREAM", "webStreamData": { "defaultUri": "" } },
        ] });
        let hosts = hosts_in(&row(&streams));
        assert_eq!(hosts, ["example.com", "shop.example.org"]);
        let one = Listed {
            number: "42".to_owned(),
            name: "Shop".to_owned(),
        };
        let found = of_sites(&one, &hosts);
        let named: Vec<(&str, &str)> = found
            .iter()
            .map(|one| (one.id.as_str(), one.label.as_str()))
            .collect();
        assert_eq!(
            named,
            [
                ("42/example.com", "Shop (example.com)"),
                ("42/shop.example.org", "Shop (shop.example.org)"),
            ]
        );
        assert!(found[0].scope.covers_site("example.com"));
        assert!(found[0].scope.covers_site("shop.example.com"));
        assert!(!found[0].scope.covers_site("shop.example.org"));
        let alone = of_sites(&one, &hosts[..1]);
        assert_eq!(alone[0].label, "Shop");
        assert_eq!(alone[0].id, found[0].id, "a second stream changes no id");
        assert_eq!(of_sites(&one, &[]), []);
    }

    #[test]
    fn a_property_without_a_name_goes_by_its_number() {
        let of = |value: Value| listed(&row(&value)).map(|one| (one.number, one.name));
        let named = of(json!({ "property": "properties/7", "displayName": "Notes" }));
        assert_eq!(named, Some(("7".to_owned(), "Notes".to_owned())));
        let nameless = of(json!({ "property": "properties/7", "displayName": "" }));
        assert_eq!(nameless, Some(("7".to_owned(), "7".to_owned())));
        assert_eq!(of(json!({ "property": "properties/seven" })), None);
        assert_eq!(of(json!({ "property": 7 })), None);
    }
}
