// SPDX-License-Identifier: Apache-2.0
//! The domain tools against a made-up registry and made-up name servers, read from the files beside the plugin.
#![allow(clippy::unwrap_used, reason = "a test stops at a file it cannot read")]

use std::fs;
use std::path::Path;
use std::sync::Arc;

use ever_pinler_catalog_api::{Catalog, Place, Problem, Rates, read_files};
use ever_pinler_core::clock::Clock;
use ever_pinler_plugin_api::plugin::{Plugin, registration_problems};
use ever_pinler_plugin_api::testing::recorded::Recorded;
use ever_pinler_plugin_tools_native_domain::{DomainRunner, Registries, ToolsDomain};
use ever_pinler_test_utils::{TEST_NOW, call_in, two_workspaces};
use ever_pinler_tool_runner_api::{
    BUSY, INPUT_REFUSED, Keys, Outcome, RunAnswer, RunRequest, ToolRunner,
};
use ever_pinler_tool_template::check_catalog;
use serde_json::{Map, Value, json};
use time::OffsetDateTime;

const EXCHANGES: &str = r#"{
  "about": "A made-up list of registries, one registry and the name servers of three domains.",
  "exchanges": [
    { "name": "list", "request": { "url": "https://data.iana.org/rdap/dns.json" },
      "answer": { "json": { "version": "1.0", "services": [
        [["test", "example"], ["http://rdap.registry.test/plain/", "https://rdap.registry.test/v1"]],
        [["busy"], ["https://rdap.busy.test/"]]
      ] } } },
    { "name": "shop", "request": { "url": "https://rdap.registry.test/v1/domain/shop.test" },
      "answer": { "json": {
        "objectClassName": "domain",
        "ldhName": "SHOP.TEST",
        "status": ["client transfer prohibited"],
        "events": [
          { "eventAction": "registration", "eventDate": "2001-04-02T10:00:00Z" },
          { "eventAction": "expiration", "eventDate": "2027-04-02T10:00:00Z" },
          { "eventAction": "last changed", "eventDate": "2026-03-01T08:30:00Z" }
        ],
        "nameservers": [{ "ldhName": "NS1.REGISTRY.TEST" }, { "ldhName": "ns2.registry.test." }],
        "entities": [
          { "roles": ["registrant"], "vcardArray": ["vcard", [["fn", {}, "text", "Jane Roe"], ["email", {}, "text", "jane.roe@example.com"]]] },
          { "roles": ["registrar"], "vcardArray": ["vcard", [["fn", {}, "text", "Example Registrar"]]] }
        ]
      } } },
    { "name": "free", "request": { "url": "https://rdap.registry.test/v1/domain/free.test" },
      "answer": { "status": 404, "json": { "errorCode": 404 } } },
    { "name": "busy", "request": { "url": "https://rdap.busy.test/domain/down.busy" },
      "answer": { "status": 503, "headers": { "Retry-After": "120" } } }
  ],
  "dns": {
    "roe.test": ["v=spf1 include:_spf.mail.test ~all", "site-verification=abc"],
    "_dmarc.roe.test": ["v=DMARC1; p=none; rua=mailto:reports@roe.test"],
    "mail._domainkey.roe.test": ["v=DKIM1; k=rsa; p=MIGfMA0GCSqGSIb3DQEBAQUAA4GNADCBiQKBgQC"],
    "bare.test": ["site-verification=abc"],
    "gone.test": { "reason": "name_not_found" }
  }
}"#;

/// A clock that stands at the test moment.
struct Still;

impl Clock for Still {
    fn now(&self) -> OffsetDateTime {
        TEST_NOW
    }
}

fn add_files(root: &Path, place: &Path, files: &mut Vec<(String, String)>) {
    for entry in fs::read_dir(place).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            add_files(root, &path, files);
            continue;
        }
        let name = path
            .strip_prefix(root)
            .unwrap()
            .to_string_lossy()
            .replace('\\', "/");
        files.push((name, fs::read_to_string(&path).unwrap()));
    }
}

/// The files beside the plugin, with the jobs they do.
fn catalog() -> Catalog {
    let crate_folder = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut files = Vec::new();
    for folder in ["catalog", "tests/catalog"] {
        let root = crate_folder.join(folder);
        add_files(&root, &root, &mut files);
    }
    let (catalog, problems) = read_files(files);
    assert_eq!(problems, Vec::<Problem>::new());
    catalog
}

fn request(catalog: &Catalog, tool: &str, input: Value) -> RunRequest {
    let tool = catalog.tools[tool].clone();
    let provider = catalog.provider_of(&tool).unwrap().clone();
    RunRequest {
        job: catalog.job_of(&tool).map(std::borrow::Cow::into_owned),
        provider,
        tool,
        input: serde_json::from_value::<Map<String, Value>>(input).unwrap(),
        open: Map::new(),
        keys: Keys::default(),
        place: Place::First,
        keep_raw: false,
        rates: Rates::default(),
    }
}

fn runner(recorded: &Arc<Recorded>) -> DomainRunner {
    DomainRunner::new(
        recorded.clone(),
        Arc::new(Still),
        Arc::new(Registries::default()),
    )
}

fn found(answer: &RunAnswer) -> Value {
    let Outcome::Found(found) = &answer.outcome else {
        return Value::Null;
    };
    found.job.clone().unwrap()
}

#[test]
fn the_files_beside_the_plugin_are_whole() {
    let catalog = catalog();
    assert_eq!(check_catalog(&catalog), Vec::<Problem>::new());
    let mut tools: Vec<&String> = catalog.tools.keys().collect();
    tools.sort();
    assert_eq!(tools, ["domain.mail-health", "domain.registration"]);
}

#[tokio::test]
async fn a_registration_names_the_registrar_and_dates_and_nobody_else() {
    let catalog = catalog();
    let recorded = Arc::new(Recorded::from_files(&[EXCHANGES]));
    let runner = runner(&recorded);
    let [workspace, _] = two_workspaces();
    let call = call_in(&workspace);
    let shop = request(
        &catalog,
        "domain.registration",
        json!({ "domain": "Shop.Test" }),
    );
    let answer = runner.run(&call, shop.clone()).await.unwrap();
    let expected = json!({
        "domain": "shop.test",
        "registrar": "Example Registrar",
        "createdAt": "2001-04-02T10:00:00Z",
        "updatedAt": "2026-03-01T08:30:00Z",
        "expiresAt": "2027-04-02T10:00:00Z",
        "status": ["client transfer prohibited"],
        "nameServers": ["ns1.registry.test", "ns2.registry.test"]
    });
    assert_eq!((found(&answer), answer.calls), (expected, 2));
    assert!(!found(&answer).to_string().contains("Jane"));
    let again = runner.run(&call, shop).await.unwrap();
    assert_eq!(again.calls, 1, "the list of registries is kept");
    assert_eq!(recorded.served("list"), 1);
    let free = request(
        &catalog,
        "domain.registration",
        json!({ "domain": "free.test" }),
    );
    let answer = runner.run(&call, free).await.unwrap();
    assert_eq!(answer.outcome, Outcome::Nothing);
}

#[tokio::test]
async fn an_ending_without_a_registry_and_a_registry_that_is_down_are_told_apart() {
    let catalog = catalog();
    let recorded = Arc::new(Recorded::from_files(&[EXCHANGES]));
    let runner = runner(&recorded);
    let [workspace, _] = two_workspaces();
    let call = call_in(&workspace);
    let unknown = request(
        &catalog,
        "domain.registration",
        json!({ "domain": "example.nowhere" }),
    );
    let refused = runner.run(&call, unknown).await.unwrap_err();
    let person = refused.person.as_deref();
    let expected = Some("No registry gives the registration of names ending in .nowhere.");
    assert_eq!((refused.code.as_ref(), person), (INPUT_REFUSED, expected));
    let down = request(
        &catalog,
        "domain.registration",
        json!({ "domain": "down.busy" }),
    );
    let busy = runner.run(&call, down).await.unwrap_err();
    assert_eq!((busy.code.as_ref(), busy.wait_seconds), (BUSY, Some(120)));
    let typed = request(
        &catalog,
        "domain.registration",
        json!({ "domain": "https://shop.test/about" }),
    );
    let refused = runner.run(&call, typed).await.unwrap_err();
    assert_eq!(refused.code.as_ref(), INPUT_REFUSED);
    assert_eq!(recorded.unanswered(), Vec::<String>::new());
}

#[tokio::test]
async fn the_mail_records_say_what_to_fix() {
    let catalog = catalog();
    let recorded = Arc::new(Recorded::from_files(&[EXCHANGES]));
    let runner = runner(&recorded);
    let [workspace, _] = two_workspaces();
    let call = call_in(&workspace);
    let input = json!({ "domain": "roe.test", "selector": "mail" });
    let answer = runner
        .run(&call, request(&catalog, "domain.mail-health", input))
        .await
        .unwrap();
    let expected = json!({
        "domain": "roe.test",
        "spf": "v=spf1 include:_spf.mail.test ~all",
        "dmarc": "v=DMARC1; p=none; rua=mailto:reports@roe.test",
        "dkim": "v=DKIM1; k=rsa; p=MIGfMA0GCSqGSIb3DQEBAQUAA4GNADCBiQKBgQC",
        "problems": ["The DMARC rule is p=none: mail that fails the checks is still delivered."]
    });
    assert_eq!((found(&answer), answer.calls), (expected, 3));
    let bare = request(
        &catalog,
        "domain.mail-health",
        json!({ "domain": "bare.test" }),
    );
    let answer = runner.run(&call, bare).await.unwrap();
    let expected = json!({
        "domain": "bare.test",
        "problems": [
            "No SPF record: receivers cannot tell which servers may send for the domain.",
            "No DMARC record: receivers get no rule for mail that fails the checks."
        ]
    });
    assert_eq!(found(&answer), expected);
    let gone = request(
        &catalog,
        "domain.mail-health",
        json!({ "domain": "gone.test" }),
    );
    let answer = runner.run(&call, gone).await.unwrap();
    assert_eq!(answer.outcome, Outcome::Nothing);
}

#[tokio::test]
async fn a_tool_of_another_plugin_is_refused_and_nothing_costs_money() {
    let catalog = catalog();
    let recorded = Arc::new(Recorded::from_files(&[EXCHANGES]));
    let runner = runner(&recorded);
    let [workspace, _] = two_workspaces();
    let call = call_in(&workspace);
    let mut other = request(
        &catalog,
        "domain.registration",
        json!({ "domain": "shop.test" }),
    );
    other.tool.id = "domain.records".to_owned();
    assert!(runner.run(&call, other).await.is_err());
    let shop = request(
        &catalog,
        "domain.registration",
        json!({ "domain": "shop.test" }),
    );
    let priced = runner.price(&call, shop).await.unwrap();
    assert_eq!((priced.most.usd, priced.waits), (Some(0.0), false));
    assert_eq!(recorded.asked().len(), 0);
}

#[test]
fn it_registers_what_its_manifest_says() {
    assert_eq!(
        registration_problems(&ToolsDomain::default()),
        Vec::<String>::new()
    );
    assert!(!ToolsDomain::default().manifest().fake);
}
