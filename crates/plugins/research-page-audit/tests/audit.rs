// SPDX-License-Identifier: Apache-2.0
//! The audit keeps the rules of a research provider, describes itself as the old one did, refuses what that one refused,
//! and says what it left out. Its findings on the recorded pages are held to in `crates/api/tests/page_audit.rs`, beside
//! the page rules of the build.
#![expect(
    clippy::expect_used,
    clippy::panic,
    reason = "a test stops at the first thing that is not as it set it up"
)]

use std::future::pending;
use std::sync::Arc;
use std::time::{Duration, Instant};

use ever_pinler_core::clock::FixedClock;
use ever_pinler_core::contract::{
    Answer, AnyContract, Call, CallError, ContractRef, Failure, Nothing,
};
use ever_pinler_core::name::PartId;
use ever_pinler_core::{PLATFORM_VERSION, async_trait};
use ever_pinler_page_rule_api::{Inspected, Inspection, PageRuleList, PageRules};
use ever_pinler_plugin_api::Version;
use ever_pinler_plugin_api::host::{Contracts, HostHandle};
use ever_pinler_plugin_api::manifest::Manifest;
use ever_pinler_plugin_api::plugin::{Plugin as _, registration_problems};
use ever_pinler_plugin_api::testing::recorded::Recorded;
use ever_pinler_plugin_research_page_audit::{AUDIT, AuditLimits, ResearchPageAudit, SiteAudit};
use ever_pinler_research_provider_api::old_shape::old_provider;
use ever_pinler_research_provider_api::testing::conformance::{
    self, Bench, Case, Ran, sample_project,
};
use ever_pinler_research_provider_api::{
    Observation, Observed, Plan, Project, ResearchProvider, RunRequest, RunResult,
};
use ever_pinler_test_utils::{TEST_NOW, call_in, two_workspaces};
use serde::Deserialize;
use serde_json::{Map, Value, json};

/// The plugins of page rules of an installation. None: it cannot be built.
type Rules = Vec<(PartId, Option<Planted>)>;

/// One page rule with this name.
#[derive(Debug, Clone, Copy)]
struct Planted {
    rule: &'static str,
    does: Does,
}

/// What a planted rule does with a page.
#[derive(Debug, Clone, Copy)]
enum Does {
    Finds,
    Fails,
    Waits,
    Calculates,
    Panics,
}

#[async_trait]
impl PageRules for Planted {
    async fn rules(&self, _: &Call, _: Nothing) -> Answer<PageRuleList> {
        let rules = json!({ "rules": [{ "id": self.rule }] });
        Ok(serde_json::from_value(rules).expect("a list of rules"))
    }

    async fn inspect(&self, _: &Call, _: Inspection) -> Answer<Inspected> {
        match self.does {
            Does::Finds => {
                let row = json!({ "kind": self.rule, "label": "Seen", "value": 1 });
                let findings = json!([{ "observation": row }]);
                let judged = json!({ "rules": [{ "rule": self.rule, "findings": findings }] });
                Ok(serde_json::from_value(judged).expect("one finding"))
            }
            Does::Fails => Err(CallError::permanent("stopped", "the plugin stopped")),
            Does::Waits => pending().await,
            // It never gives its thread back, as an endless calculation would.
            Does::Calculates => loop {
                std::thread::sleep(Duration::from_millis(5));
            },
            Does::Panics => panic!("the planted rule panics"),
        }
    }
}

/// The contracts the audit asks its host for.
struct Installed(Rules);

impl Contracts for Installed {
    fn find(&self, contract: &ContractRef) -> Answer<AnyContract> {
        let log = format!("{contract} cannot be built");
        Err(CallError::halt("broken_part", log))
    }

    fn every(&self, contract: &ContractRef) -> Answer<Vec<(PartId, Answer<AnyContract>)>> {
        let built = |rule: Planted| AnyContract::new(Arc::new(rule) as Arc<dyn PageRules>);
        let plugins = self.0.iter().map(|(plugin, rule)| {
            let rule = rule.map(built);
            (
                plugin.clone(),
                rule.ok_or(()).or_else(|()| self.find(contract)),
            )
        });
        Ok(plugins.collect())
    }
}

fn plugin(id: &'static str, rule: &'static str, does: Does) -> (PartId, Option<Planted>) {
    (PartId::from_static(id), Some(Planted { rule, does }))
}

/// Three plugins that all fail in a way of their own.
fn failing_rules() -> Rules {
    vec![
        plugin("example.fails", "a-rule", Does::Fails),
        (PartId::from_static("example.gone"), None),
        plugin("example.misnamed", "Not a name", Does::Finds),
    ]
}

fn audit(site: &Arc<Recorded>, rules: Rules) -> SiteAudit {
    let clock = Arc::new(FixedClock::at(TEST_NOW));
    let host = HostHandle::builder(ResearchPageAudit.manifest().id, clock)
        .outbound(site.clone())
        .contracts(Arc::new(Installed(rules)))
        .build();
    SiteAudit::new(host)
}

/// A site with these pages by their path, each with its status. The rest of it is not found.
fn site(pages: &[(&str, u16, &str)]) -> Arc<Recorded> {
    let exchange = |address: String, status: u16, text: &str| {
        json!({
            "name": address,
            "request": { "url": address },
            "answer": { "status": status, "headers": { "content-type": "text/html" }, "text": text },
        })
    };
    let host = "https://salon.example.com";
    let pages = pages.iter();
    let pages = pages.map(|(path, status, text)| exchange(format!("{host}{path}"), *status, text));
    let rest = exchange(format!("{host}/*"), 404, "");
    let exchanges: Vec<Value> = pages.chain([rest]).collect();
    let file = json!({ "exchanges": exchanges }).to_string();
    Arc::new(Recorded::from_files(&[&file]))
}

fn call() -> Call {
    let [workspace, _] = two_workspaces();
    call_in(&workspace)
}

fn request(input: Value) -> RunRequest {
    RunRequest {
        operation: AUDIT.to_owned(),
        input: serde_json::from_value(input).expect("the values of a form"),
        project: sample_project(),
    }
}

/// The findings of a pasted page that has all it needs.
fn sound_page() -> (&'static str, RunResult) {
    let html = "<html lang=en><title>Salon</title><meta name=description content=Bookings>\
                <link rel=canonical href=/><h1>Bookings</h1><a href=/prices#top>Prices</a>\
                <a href=/prices>Prices</a><a href=https://example.com/>Others</a>";
    let row = |label: &str, value: Value| {
        json!({
            "kind": "audit",
            "label": label,
            "value": value,
            "url": "https://salon.example.com/",
            "details": { "method": "snapshot" },
        })
    };
    let rows = json!([
        row("Page title", json!("Salon")),
        row("Meta description", json!("Bookings")),
        row("Primary headings", json!(1)),
        row("Declared canonical", json!("/")),
        row("Indexing directives", Value::Null),
        row("Structured data blocks", json!(0)),
        row("HTML language", json!("en")),
        row("Internal link destinations", json!(1)),
    ]);
    let result = json!({ "observations": rows, "recommendations": [] });
    (html, serde_json::from_value(result).expect("a result"))
}

struct AuditBench;

impl Bench for AuditBench {
    fn provider(&self) -> Arc<dyn ResearchProvider> {
        Arc::new(audit(&site(&[("/", 503, "")]), Rules::new()))
    }

    fn manifest(&self) -> Manifest {
        ResearchPageAudit.manifest()
    }

    fn cases(&self) -> Vec<Case> {
        let (html, findings) = sound_page();
        let case = |name: &str, input: Value| Case::new(name, AUDIT, input);
        let mut cases = vec![
            case("a pasted page", json!({ "html": html })).runs(Ran::Result(findings)),
            case(
                "every field",
                json!({
                    "url": "https://www.salon.example.com/start", "maxPages": "7", "discovery": "sitemaps",
                    "sitemapUrl": "https://salon.example.com/map.xml",
                }),
            ),
            case(
                "a sitemap alone",
                json!({ "sitemapUrl": "https://salon.example.com/map.xml" }),
            ),
            case(
                "an empty address is the home page",
                json!({ "url": "", "html": html }),
            ),
        ];
        let refused = refusals().into_iter();
        cases.extend(refused.map(|(name, input, sentence)| case(name, input).refuses(sentence)));
        cases
    }
}

/// Every input the audit does not take, and what a person reads then.
fn refusals() -> Vec<(&'static str, Value, &'static str)> {
    let long = format!("https://salon.example.com/{}", "a".repeat(2048));
    let not_web = "Only HTTP and HTTPS URLs without credentials are supported.";
    let elsewhere = "The crawl is limited to public pages on the project domain.";
    let given = |sitemap: &str| json!({ "sitemapUrl": sitemap });
    vec![
        (
            "too many pages",
            json!({ "maxPages": 51 }),
            "Maximum pages must be an integer from 1 to 50.",
        ),
        (
            "a number as address",
            json!({ "url": 5 }),
            "Starting URL must be a text of at most 2048 characters.",
        ),
        (
            "a long address",
            json!({ "url": long }),
            "Starting URL must be a text of at most 2048 characters.",
        ),
        (
            "a word as address",
            json!({ "url": "salon" }),
            "Starting URL must be an absolute HTTP or HTTPS URL.",
        ),
        (
            "a mail address",
            json!({ "url": "mailto:hello@salon.example.com" }),
            not_web,
        ),
        (
            "an address with a password",
            json!({ "url": "https://a:b@salon.example.com/" }),
            not_web,
        ),
        (
            "another site",
            json!({ "url": "https://example.com/" }),
            "The starting URL must belong to the project domain.",
        ),
        (
            "an empty page",
            json!({ "html": "" }),
            "HTML snapshot must be a text of 1 to 2000000 characters.",
        ),
        (
            "another way of discovery",
            json!({ "discovery": "guess" }),
            "Page discovery must be links or sitemaps.",
        ),
        (
            "an empty sitemap address",
            given(""),
            "Sitemap URL must be a text of 1 to 2048 characters.",
        ),
        (
            "a word as sitemap",
            given("map"),
            "Sitemap URL must be an absolute HTTP or HTTPS URL.",
        ),
        (
            "a sitemap elsewhere",
            given("https://example.com/map.xml"),
            elsewhere,
        ),
        (
            "a sitemap on another port",
            given("https://salon.example.com:8443/map.xml"),
            elsewhere,
        ),
        (
            "a sitemap without its search",
            json!({ "discovery": "links", "sitemapUrl": "https://salon.example.com/map.xml" }),
            "Select sitemap discovery to use a sitemap URL.",
        ),
        (
            "a pasted page with a sitemap",
            json!({ "html": "<p>", "discovery": "sitemaps" }),
            "Sitemap discovery requires a live URL audit. Remove the HTML snapshot to continue.",
        ),
        (
            "a rule nobody has",
            json!({ "pageRule": "uninstalled" }),
            "Unknown optional page rule.",
        ),
        (
            "a rule that is no text",
            json!({ "pageRule": 1 }),
            "Unknown optional page rule.",
        ),
    ]
}

#[tokio::test]
async fn it_keeps_the_rules_of_a_provider() {
    conformance::provider(&AuditBench).await;
}

#[test]
fn it_registers_what_its_manifest_says_and_describes_itself_as_before() {
    let manifest = ResearchPageAudit.manifest();
    let platform = Version::parse(PLATFORM_VERSION).expect("a version");
    assert_eq!(manifest.problems(&platform), Vec::<String>::new());
    assert_eq!(
        registration_problems(&ResearchPageAudit),
        Vec::<String>::new()
    );

    let file = include_str!("../../../../tests/golden/extensions/registries.json");
    let file: Value = serde_json::from_str(file).expect("the old lists");
    let old = file["providers"].as_array().expect("the old list").iter();
    let mut old = old.filter(|one| one["id"] == "page-audit");
    let rules = |list: &str| {
        assert_eq!(list, "page-rules.opt-in");
        vec!["structured-page-evidence".to_owned()]
    };
    assert_eq!(Some(&old_provider(&manifest, true, &rules)), old.next());
}

#[derive(Deserialize)]
struct OldPlan {
    provider: String,
    input: Map<String, Value>,
    project: Project,
    error: Option<String>,
}

#[tokio::test]
async fn it_plans_every_recorded_input_as_before() {
    let file = include_str!("../../../../tests/golden/extensions/plan.json");
    let mut file: Value = serde_json::from_str(file).expect("the old plans");
    let old: Vec<Value> = serde_json::from_value(file["cases"].take()).expect("the old plans");
    let old = old
        .into_iter()
        .filter(|case| case["provider"] == "page-audit");
    let audit = audit(&site(&[]), Rules::new());
    let mut count = 0;
    for case in old {
        let case: OldPlan = serde_json::from_value(case).expect("an old plan");
        // An input whose numbers are written in a way of their own stands as its text.
        let input = match case.input.get("$json").and_then(Value::as_str) {
            Some(text) => serde_json::from_str(text).expect("the input"),
            None => case.input,
        };
        let name = format!("{} {input:?}", case.provider);
        let request = RunRequest {
            operation: AUDIT.to_owned(),
            input,
            project: case.project,
        };
        let planned = audit.plan(&call(), request).await;
        let planned = planned.map_err(|error| error.person.expect("a sentence"));
        assert_eq!(planned, case.error.map_or(Ok(Plan::FREE), Err), "{name}");
        count += 1;
    }
    assert!(count >= 28, "{count} old plans");
}

fn row<'a>(result: &'a RunResult, label: &str) -> &'a Observation {
    let mut rows = result.observations.iter();
    let row = rows.find(|row| row.label == label);
    row.unwrap_or_else(|| panic!("no row {label}"))
}

fn coverage<'a>(result: &'a RunResult, name: &str) -> &'a Value {
    let row = row(result, "Discovered pages inspected");
    &row.details.as_ref().expect("its details")[name]
}

#[tokio::test]
async fn an_address_too_long_and_a_link_too_many_are_told_and_not_followed() {
    let long = format!("<a href=/{}>Long</a>", "a".repeat(2100));
    let many: Vec<String> = (0..120)
        .map(|page| format!("<a href=/p{page}>{page}</a>"))
        .collect();
    let many = many.concat();
    let web = site(&[("/", 200, &format!("{long}{many}"))]);
    let audit = audit(&web, Rules::new());
    let result = audit.run(&call(), request(json!({ "maxPages": 2 }))).await;
    let result = result.expect("the findings");
    let links = &row(&result, "Internal link destinations").value;
    assert_eq!(*links, Some(Observed::Number(121.into())));
    assert_eq!(
        *coverage(&result, "remaining"),
        98,
        "100 addresses, two of them read"
    );
    let reasons = [
        "A discovered URL exceeded the URL length limit.",
        "The link discovery queue limit left additional links unqueued.",
        "The page attempt limit left discovered URLs uninspected.",
        "One or more attempted pages could not be inspected as HTML.",
    ];
    assert_eq!(*coverage(&result, "reasons"), json!(reasons));
    let attempts = coverage(&result, "attempts");
    assert_eq!(attempts[1]["outcome"], "HTTP 404");
}

#[tokio::test]
async fn a_start_page_nobody_can_read_fails_the_run_and_a_sitemap_saves_it() {
    let failing = json!({ "exchanges": [
        { "name": "robots", "request": { "url": "https://salon.example.com/robots.txt" }, "answer": { "status": 404 } },
        { "name": "map", "request": { "url": "https://salon.example.com/map.xml" },
          "answer": { "status": 200, "text": "<urlset><url><loc>https://salon.example.com/a</loc></url></urlset>" } },
        { "name": "home", "request": { "url": "https://salon.example.com/" }, "answer": { "reason": "timed_out" } },
        { "name": "a", "request": { "url": "https://salon.example.com/a" },
          "answer": { "status": 200, "headers": { "content-type": "text/html" }, "text": "<h1>A</h1>" } },
    ] });
    let web = Arc::new(Recorded::from_files(&[&failing.to_string()]));
    let audit = audit(&web, Rules::new());
    let failed = audit.run(&call(), request(json!({}))).await;
    let failed = failed.expect_err("no page");
    assert_eq!(failed.kind, Failure::Permanent);
    assert_eq!(failed.log, "The site did not answer in time.");
    assert_eq!(
        failed.person.as_deref(),
        Some("The site could not be audited. The site did not answer in time.")
    );

    let input = json!({ "sitemapUrl": "https://salon.example.com/map.xml", "maxPages": 2 });
    let result = audit
        .run(&call(), request(input))
        .await
        .expect("the findings");
    let lost = row(&result, "Collection unavailable");
    let sentence = "The site did not answer in time.".to_owned();
    assert_eq!(lost.value, Some(Observed::Text(sentence)));
    assert_eq!(
        *coverage(&result, "inspectedUrls"),
        json!(["https://salon.example.com/a"])
    );
}

/// A rule that fails must not cost the person the audit. The page would look better than it is, so a row says so and
/// names the plugin for who mends it.
#[tokio::test]
async fn an_audit_goes_on_without_the_rules_that_fail_and_says_so() {
    let (html, findings) = sound_page();
    let web = site(&[("/", 200, html), ("/prices", 200, html)]);
    for (input, pages) in [(json!({ "html": html }), 1), (json!({ "maxPages": 2 }), 2)] {
        let whole = audit(&web, Rules::new())
            .run(&call(), request(input.clone()))
            .await;
        let whole = whole.expect("the findings");
        let result = audit(&web, failing_rules())
            .run(&call(), request(input.clone()))
            .await;
        let mut result = result.expect("the findings");
        let missing = result.observations.pop().expect("the last row");
        assert_eq!(
            serde_json::to_value(&missing).expect("a row"),
            json!({
                "kind": "rule-coverage",
                "label": "Page checks that did not run",
                "value": 3,
                "url": "https://salon.example.com/",
                "details": {
                    "reasons": [
                        "Some checks could not run, so what they look for is missing from these findings.",
                    ],
                    "plugins": [
                        { "plugin": "example.gone", "reason": "broken_part" },
                        { "plugin": "example.misnamed", "reason": "invalid_rule" },
                        { "plugin": "example.fails", "reason": "stopped", "pages": pages },
                    ],
                },
            })
        );
        assert_eq!(result.recommendations, whole.recommendations, "{input}");
        assert_eq!(result.observations.len(), whole.observations.len());
        assert!(result.observations.len() >= findings.observations.len());
    }
}

/// A rule may hang, calculate without an end or panic. It costs the person what that rule would have found, and no more
/// time than one page may take.
#[tokio::test]
async fn an_audit_goes_on_without_the_rules_that_hang_or_panic() {
    let (html, _) = sound_page();
    let web = site(&[("/", 200, html), ("/prices", 200, html)]);
    let rules = vec![
        plugin("example.waits", "waits", Does::Waits),
        plugin("example.panics", "panics", Does::Panics),
        plugin("example.calculates", "calculates", Does::Calculates),
        plugin("example.works", "works", Does::Finds),
    ];
    let limits = AuditLimits {
        rules: Duration::from_millis(200),
        ..AuditLimits::default()
    };
    let audit = audit(&web, rules).limits(limits);
    let began = Instant::now();
    let result = audit.run(&call(), request(json!({ "maxPages": 2 }))).await;
    let result = result.expect("the findings");
    assert!(began.elapsed() < Duration::from_secs(30));
    assert_eq!(
        *coverage(&result, "inspectedUrls"),
        json!([
            "https://salon.example.com/",
            "https://salon.example.com/prices"
        ])
    );
    let found = result.observations.iter().filter(|row| row.kind == "works");
    assert_eq!(found.count(), 2);
    let missing = row(&result, "Page checks that did not run");
    let plugins = &missing.details.as_ref().expect("its details")["plugins"];
    let failed =
        |plugin: &str, reason: &str| json!({ "plugin": plugin, "reason": reason, "pages": 2 });
    assert_eq!(
        *plugins,
        json!([
            failed("example.waits", "timed_out"),
            failed("example.panics", "panicked"),
            failed("example.calculates", "timed_out"),
        ])
    );
}

/// The rule may be one of the plugin that is missing, so nobody is told that it does not exist.
#[tokio::test]
async fn a_chosen_rule_nobody_finds_may_belong_to_a_plugin_that_cannot_run() {
    let audit = audit(&site(&[]), failing_rules());
    let asked = request(json!({ "html": "<p>", "pageRule": "uninstalled" }));
    let refused = audit.plan(&call(), asked).await.expect_err("no such rule");
    let sentence = "This page rule is unknown, or the plugin it belongs to cannot run right now.";
    assert_eq!(refused.person.as_deref(), Some(sentence));
}

/// Formatting that is never closed is written again into every paragraph: fifty million elements.
fn unreadable_page() -> String {
    let formatting: Vec<String> = (0..500).map(|number| format!("<b {number}>")).collect();
    format!("<p>{}{}", formatting.concat(), "<p>x".repeat(100_000))
}

#[tokio::test]
async fn a_page_nobody_can_read_into_a_tree_is_left_out_and_the_others_are_kept() {
    let page = unreadable_page();
    let web = site(&[
        ("/", 200, "<h1>Home</h1><a href=/large>Large</a>"),
        ("/large", 200, &page),
    ]);
    let audit = audit(&web, Rules::new());
    let result = audit.run(&call(), request(json!({ "maxPages": 5 }))).await;
    let result = result.expect("the findings");
    let lost = row(&result, "Collection unavailable");
    let sentence = "The page is too large or too deeply nested to read.";
    assert_eq!(lost.value, Some(Observed::Text(sentence.to_owned())));
    assert_eq!(lost.url.as_deref(), Some("https://salon.example.com/large"));
    assert_eq!(
        *coverage(&result, "inspectedUrls"),
        json!(["https://salon.example.com/"])
    );
    assert_eq!(
        *coverage(&result, "reasons"),
        json!(["One or more attempted pages could not be inspected as HTML."])
    );

    let only = json!({ "url": "https://salon.example.com/large" });
    for input in [only, json!({ "html": page })] {
        let failed = audit
            .run(&call(), request(input))
            .await
            .expect_err("no page");
        let told = format!("The site could not be audited. {sentence}");
        assert_eq!(failed.person, Some(told));
    }
}

/// The old audit counted the title of a drawing as one of the page.
#[tokio::test]
async fn the_title_of_a_drawing_is_no_title_of_the_page() {
    let audit = audit(&site(&[]), Rules::new());
    let drawing = "<svg><title>Icon</title></svg>";
    for (title, value, advice) in [
        ("<title>Salon</title>", Some("Salon"), None),
        (
            "",
            None,
            Some("The snapshot contains 0 title elements and needs one nonempty title."),
        ),
        (
            "<title>Salon</title><title>Prices</title>",
            Some("Salon"),
            Some("The snapshot contains 2 title elements and needs one nonempty title."),
        ),
    ] {
        let html = format!("{title}<h1>Bookings</h1>{drawing}");
        let result = audit.run(&call(), request(json!({ "html": html }))).await;
        let result = result.expect("the findings");
        let shown = value.map(|value| Observed::Text(value.to_owned()));
        assert_eq!(row(&result, "Page title").value, shown);
        let mut advised = result.recommendations.iter();
        let advised = advised.find(|one| one.title == "Set one descriptive page title");
        assert_eq!(advised.map(|one| one.reason.as_str()), advice);
    }
}
