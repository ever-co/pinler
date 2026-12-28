// SPDX-License-Identifier: Apache-2.0
//! The suppliers under the ids, the names and the accounts the old list gave them, and which account is enough.

use std::collections::BTreeSet;

use ever_pinler_core::contract::Nothing;
use ever_pinler_plugin_api::plugin::Plugin as _;
use ever_pinler_plugin_research_google::Google;
use ever_pinler_research_provider_api::old_shape::old_provider;
use ever_pinler_supplier_evidence::testing::old_listing;
use serde_json::{Value, json};

use crate::support::{Fields, account, answers, call, provider, short_account};

const OLD: &str = include_str!("../../../../../tests/golden/extensions/registries.json");
const TABLE: &str = include_str!("../../../../../tests/golden/extensions/configured.json");

#[test]
fn both_are_listed_as_the_old_app_listed_them() {
    for google in Google::ALL {
        let old = old_listing(OLD, google.stored_id());
        let new = old_provider(&google.manifest(), false, &|_| Vec::new());
        for member in [
            "id",
            "name",
            "credentialFields",
            "operations",
            "capabilities",
        ] {
            assert_eq!(new[member], old[member], "{} {member}", google.stored_id());
        }
    }
}

/// Whether the account is enough, as the host finds out: the fields first, then the plugin.
async fn is_enough(google: Google, account: &Fields) -> bool {
    let filled: BTreeSet<&str> = account.keys().map(String::as_str).collect();
    let supplier = answers(&[]);
    let provider = provider(google, account, &supplier);
    let configured = provider.configured(&call(), Nothing {}).await;
    let configured = configured.expect("an answer");
    assert_eq!(supplier.asked().len(), 0, "nobody is asked");
    google.manifest().credentials.is_complete(&filled) && configured
}

#[tokio::test]
async fn an_account_is_enough_when_it_was_in_the_old_app() {
    let table: Value = serde_json::from_str(TABLE).expect("the old table");
    for google in Google::ALL {
        let mut whole = account(google);
        whole.extend(short_account(google));
        let rows = table["table"].as_array().expect("the suppliers").iter();
        let mut of_supplier = rows.filter(|one| one["id"] == google.stored_id());
        let rows = of_supplier.next().expect("the supplier")["rows"].as_array();
        let mut checked = 0;
        for row in rows.expect("the rows") {
            let label = row["label"].as_str().expect("a label");
            let mut account = whole.clone();
            if let Some(field) = label.strip_prefix("all saved but ") {
                assert!(account.remove(field).is_some(), "{label}");
            } else if label == "an empty saved set" {
                account.clear();
            } else if label != "every field saved" {
                continue;
            }
            let enough = is_enough(google, &account).await;
            assert_eq!(
                json!(enough),
                row["configured"],
                "{} {label}",
                google.stored_id()
            );
            checked += 1;
        }
        assert_eq!(checked, 8, "{}", google.stored_id());
    }
}

#[tokio::test]
async fn an_account_is_not_enough_when_its_property_is_of_another_domain() {
    for (google, field, value, enough) in [
        (
            Google::SearchConsole,
            "siteUrl",
            "sc-domain:other.example",
            false,
        ),
        (
            Google::SearchConsole,
            "siteUrl",
            "https://www.example.com/",
            false,
        ),
        (
            Google::SearchConsole,
            "siteUrl",
            "https://example.com/shop/",
            true,
        ),
        (Google::SearchConsole, "siteUrl", "example.com", false),
        (Google::SearchConsole, "domain", "shop.example.com", true),
        (
            Google::SearchConsole,
            "domain",
            "https://example.com",
            false,
        ),
        (Google::Analytics, "propertyId", "properties/42", false),
        (
            Google::Analytics,
            "propertyId",
            "123456789012345678901",
            false,
        ),
        (Google::Analytics, "domain", "exa_mple.com", false),
    ] {
        let mut account = account(google);
        account.insert(field.to_owned(), value.to_owned());
        assert_eq!(is_enough(google, &account).await, enough, "{field} {value}");
    }
}
