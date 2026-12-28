// SPDX-License-Identifier: Apache-2.0
//! Every function of the engine answers as the old one did, on the cases in `tests/golden/submissions`.
#![expect(
    clippy::expect_used,
    clippy::panic,
    reason = "a test stops where it fails, and names the file it cannot read"
)]

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

use ever_pinler_destination_api::{Ordering, Playbook, PreparedChange, TargetFile};
use ever_pinler_destinations::check::{FACTS, Issue, METHODS, parse_playbook, read_playbook};
use ever_pinler_destinations::handoff::{
    Receipt, agent_steps, manual_link, on_site, receipt_for, same_receipt,
};
use ever_pinler_destinations::links::linked_lists;
use ever_pinler_destinations::listing::{
    indexable, product_addresses, product_link, read_page, unqueried,
};
use ever_pinler_destinations::markdown::{
    Placing, Product, find_existing, insert_entry, list_sections,
};
use ever_pinler_destinations::registry::{mcp_listing_url, mcp_registry_change, mcp_server_name};
use ever_pinler_destinations::render::{
    EntryValues, entry_path, render, search_address, search_match, used_fields,
};
use ever_pinler_destinations::summary::{
    entry_with_summary, summary_max_length, takes_list_line, takes_registry_description,
};
use ever_pinler_destinations::{
    Catalogue, EntryProfile, FactSource, PrepareInput, Source, check_eligibility,
    effective_automation, entry_values, github_repository, in_load_order, is_playbook_file,
    is_stale, operator_files, prepare_submission, slugify,
};
use ever_pinler_golden_cases::{Cases, GoldenError, cases, check, check_refusals};
use ever_pinler_submissions_api::ProductKind;
use serde::Deserialize;
use serde_json::{Value, json};
use time::OffsetDateTime;
use time::format_description::well_known::Rfc3339;

fn catalog_folder() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../packages/destinations/catalog")
}

fn json_files(folder: &Path, found: &mut Vec<PathBuf>) {
    let entries = fs::read_dir(folder).expect("the folder of the catalog");
    for entry in entries {
        let path = entry.expect("an entry").path();
        if path.is_dir() {
            json_files(&path, found);
        } else if path.extension().is_some_and(|one| one == "json") {
            found.push(path);
        }
    }
}

/// The 98 playbooks the old code shipped, which the golden files name by id.
static SHIPPED: LazyLock<BTreeMap<String, Playbook>> = LazyLock::new(|| {
    let mut paths = Vec::new();
    json_files(&catalog_folder(), &mut paths);
    let mut all = BTreeMap::new();
    for path in paths {
        let text = fs::read_to_string(&path).expect("a file");
        let value: Value = serde_json::from_str(&text).expect("JSON");
        let playbook =
            read_playbook(&value).unwrap_or_else(|issues| panic!("{}: {issues:?}", path.display()));
        all.insert(playbook.id.clone(), playbook);
    }
    all
});

fn playbook_of(value: &Value) -> Playbook {
    if let Some(id) = value.as_str() {
        return SHIPPED
            .get(id)
            .cloned()
            .unwrap_or_else(|| panic!("no playbook {id}"));
    }
    serde_json::from_value(value.clone()).expect("a playbook")
}

fn moment(value: &str) -> OffsetDateTime {
    OffsetDateTime::parse(value, &Rfc3339).expect("a time")
}

fn kind_of(profile: &Value) -> ProductKind {
    let word = profile["kind"].as_str().unwrap_or("other");
    ProductKind::parse(word).expect("a kind")
}

fn profile_of(value: &Value) -> EntryProfile {
    serde_json::from_value(value.clone()).expect("a profile")
}

fn quoted(values: &[&str]) -> String {
    let each: Vec<String> = values.iter().map(|value| format!("\"{value}\"")).collect();
    each.join("|")
}

/// The catalog added six facts and the method `agent-api` since the old reader. A refusal that lists the choices names
/// them too, so the comparison reads it with the old lists.
fn with_the_old_lists(message: &str) -> String {
    let old_facts = quoted(&FACTS[..9]);
    let old_methods: Vec<&str> = METHODS
        .iter()
        .copied()
        .filter(|one| *one != "agent-api")
        .collect();
    message
        .replace(&quoted(FACTS), &old_facts)
        .replace(&quoted(METHODS), &quoted(&old_methods))
}

#[test]
fn a_playbook_file_is_read_and_refused_as_before() -> Result<(), GoldenError> {
    let file = cases!("submissions/playbook-schema");
    let (kept, repaired) = without(file, |case| case["input"][0]["verifiedAt"] == "2026-13-45");
    // Repaired (spec 029, found on the way 5): the old schema took a day that does not exist; a file now names it.
    assert_eq!(repaired.len(), 1);
    let refused = parse_playbook(&repaired[0]["input"][0]).expect_err("a day that does not exist");
    let refused: Vec<String> = refused.iter().map(Issue::line).collect();
    assert_eq!(
        refused,
        ["verifiedAt Give a day that exists, as YYYY-MM-DD."]
    );
    let kept = Cases {
        file: file.file,
        text: &kept,
    };
    check(kept, |(value,): (Value,)| {
        let issues = match parse_playbook(&value) {
            Ok(data) => return json!({ "success": true, "data": data }),
            Err(issues) => issues,
        };
        let issues: Vec<Value> = issues
            .iter()
            .map(|issue| {
                let message = with_the_old_lists(&issue.message);
                json!({ "path": issue.path, "code": issue.code, "message": message })
            })
            .collect();
        json!({ "success": false, "issues": issues })
    })
}

#[test]
fn the_shipped_playbooks_all_load() {
    assert_eq!(SHIPPED.len(), 98);
}

#[test]
fn slugs_repositories_and_fields_are_the_old_ones() -> Result<(), GoldenError> {
    check(cases!("submissions/slugify"), |(value,): (String,)| {
        slugify(&value)
    })?;
    check(
        cases!("submissions/github-repository"),
        |(url,): (Option<String>,)| github_repository(url.as_deref()),
    )?;
    check(
        cases!("submissions/used-fields"),
        |(template,): (String,)| used_fields(&template),
    )?;
    check(cases!("submissions/entry-values"), |input: Vec<Value>| {
        let category = input.get(1).and_then(Value::as_str).unwrap_or_default();
        entry_values(&profile_of(&input[0]), category)
    })
}

#[test]
fn templates_are_filled_as_before() -> Result<(), GoldenError> {
    check_refusals(
        cases!("submissions/render"),
        |(template, values): (String, EntryValues)| render(&template, &values),
    )?;
    check(
        cases!("submissions/entry-path"),
        |(template, values): (String, EntryValues)| entry_path(&template, &values),
    )?;
    check_refusals(
        cases!("submissions/search-address"),
        |(template, profile): (String, Value)| search_address(&template, &profile_of(&profile)),
    )?;
    check(
        cases!("submissions/search-match"),
        |(template, profile): (String, Value)| search_match(&template, &profile_of(&profile)),
    )
}

#[test]
fn eligibility_and_staleness_are_the_old_ones() -> Result<(), GoldenError> {
    check(
        cases!("submissions/check-eligibility"),
        |input: Vec<Value>| {
            let playbook = playbook_of(&input[0]);
            let source: FactSource = serde_json::from_value(input[1].clone()).expect("facts");
            let now = moment(input[2].as_str().expect("a time"));
            check_eligibility(&playbook, &source, now)
        },
    )?;
    check(
        cases!("submissions/effective-automation"),
        |(playbook, now): (Value, String)| {
            effective_automation(&playbook_of(&playbook), moment(&now))
        },
    )?;
    let file = cases!("submissions/is-stale");
    let (kept, repaired) = without(file, |case| case["input"][0]["verifiedAt"] == "2026-13-45");
    let kept = Cases {
        file: file.file,
        text: &kept,
    };
    check(kept, |(playbook, now): (Value, String)| {
        is_stale(&playbook_of(&playbook), moment(&now))
    })?;
    // Repaired (spec 029, found on the way 5): a day that does not exist counts as no day, so the playbook is stale.
    assert_eq!(repaired.len(), 1);
    let playbook = playbook_of(&repaired[0]["input"][0]);
    assert!(is_stale(&playbook, moment("2030-01-01T00:00:00.000Z")));
    let refused = parse_playbook(&repaired[0]["input"][0]).expect_err("a day that does not exist");
    assert_eq!(
        refused[0].line(),
        "verifiedAt Give a day that exists, as YYYY-MM-DD."
    );
    Ok(())
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct PlacingIn {
    section: Option<String>,
    ordering: Ordering,
    sort_key: String,
}

fn insert(markdown: &str, entry: &str, placing: &PlacingIn) -> Result<Value, String> {
    let placing = Placing {
        section: placing.section.as_deref(),
        ordering: placing.ordering,
        sort_key: &placing.sort_key,
    };
    let inserted = insert_entry(markdown, entry, &placing).map_err(|refused| refused.0)?;
    Ok(serde_json::to_value(inserted).expect("JSON"))
}

#[test]
fn lists_are_read_as_before() -> Result<(), GoldenError> {
    check(
        cases!("submissions/list-sections"),
        |(markdown,): (String,)| list_sections(&markdown),
    )?;
    check_refusals(
        cases!("submissions/insert-entry"),
        |(markdown, entry, placing): (String, String, PlacingIn)| {
            insert(&markdown, &entry, &placing)
        },
    )?;
    check(
        cases!("submissions/find-existing"),
        |(markdown, product): (String, Value)| {
            let product = Product {
                name: product["name"].as_str().unwrap_or_default(),
                repository_url: product["repositoryUrl"].as_str(),
                website_url: product["websiteUrl"].as_str(),
            };
            find_existing(&markdown, &product)
        },
    )
}

fn repaired_cases(cases: Cases<'_>) -> Vec<Value> {
    let file: Value = serde_json::from_str(cases.text).expect("a golden file");
    file["cases"].as_array().cloned().unwrap_or_default()
}

/// T1220a: the old code gave every line the first ending of the file. Now each line keeps its own, and the new line
/// takes the ending of the line before it, so a pull request changes one line. Everything else is the old answer.
#[test]
fn every_line_keeps_its_own_ending() {
    let expected = [
        "## Tools\r\n\r\n- [Alpha](https://github.com/a/alpha) - A.\n- [Pg Bridge](https://github.com/example-org/pg-bridge) - Does one thing well.\n- [Zinc](https://github.com/z/zinc) - Z.\n",
        "## Tools\n\n- [Alpha](https://github.com/a/alpha) - A.\r\n- [Zinc](https://github.com/z/zinc) - Z.\n- [Pg Bridge](https://github.com/example-org/pg-bridge) - Does one thing well.\n\n## Other\n\n- [Kilo](https://github.com/k/kilo) - K.\n",
    ];
    let cases = repaired_cases(cases!("submissions/insert-entry-repaired"));
    assert_eq!(cases.len(), expected.len());
    for (case, content) in cases.iter().zip(expected) {
        let (markdown, entry, placing): (String, String, PlacingIn) =
            serde_json::from_value(case["input"].clone()).expect("an input");
        let mut inserted = insert(&markdown, &entry, &placing).expect("a place");
        assert_eq!(inserted["content"], content);
        let mut old = case["output"].clone();
        old["content"] = Value::Null;
        inserted["content"] = Value::Null;
        assert_eq!(inserted, old);
    }
    let last_without_ending =
        "- [Alpha](https://a.example.com) - A.\r\n- [Beta](https://b.example.com) - B.";
    let anywhere = PlacingIn {
        section: None,
        ordering: Ordering::Append,
        sort_key: "Pg Bridge".to_owned(),
    };
    let inserted = insert(
        last_without_ending,
        "[Pg Bridge](https://pg-bridge.example.com) - P.",
        &anywhere,
    );
    let expected = "- [Alpha](https://a.example.com) - A.\r\n- [Beta](https://b.example.com) - B.\r\n- [Pg Bridge](https://pg-bridge.example.com) - P.";
    assert_eq!(inserted.expect("a place")["content"], expected);
}

/// T1220a: an address counts at every place of a line, and only where it stands alone.
#[test]
fn an_address_counts_only_where_it_stands_alone() {
    let expected = [
        json!([]),
        json!([{ "line": 1, "text": "- See https://x.ai. It is the product." }]),
        json!([{
            "line": 1,
            "text": "- [Aim](https://x.aim) and [X](https://x.ai) - Two links."
        }]),
    ];
    let cases = repaired_cases(cases!("submissions/find-existing-repaired"));
    assert_eq!(cases.len(), expected.len());
    for (case, answer) in cases.iter().zip(expected) {
        let markdown = case["input"][0].as_str().unwrap_or_default();
        let product = &case["input"][1];
        let product = Product {
            name: product["name"].as_str().unwrap_or_default(),
            repository_url: product["repositoryUrl"].as_str(),
            website_url: product["websiteUrl"].as_str(),
        };
        let found = serde_json::to_value(find_existing(markdown, &product)).expect("JSON");
        assert_eq!(found, answer);
    }
    let product = Product {
        name: "X",
        repository_url: None,
        website_url: Some("https://x.ai"),
    };
    assert_eq!(
        find_existing("- [Docs](https://docs.x.ai) - Docs.", &product),
        []
    );
    assert_eq!(
        find_existing("- [X](https://www.x.ai/) - It.", &product).len(),
        1
    );
}

#[test]
fn summaries_take_the_limit_and_the_place_of_each_destination() -> Result<(), GoldenError> {
    check(
        cases!("submissions/summary-max-length"),
        |(playbook,): (Value,)| summary_max_length(&playbook_of(&playbook)),
    )?;
    check_refusals(
        cases!("submissions/entry-with-summary"),
        |input: Vec<Value>| {
            let playbook = playbook_of(&input[0]);
            let summary = input[2].as_str().unwrap_or_default();
            entry_with_summary(
                &playbook,
                &profile_of(&input[1]),
                summary,
                input[3].as_str(),
            )
        },
    )?;
    check(cases!("submissions/summary-limits"), |input: Vec<Value>| {
        let playbook = playbook_of(&input[0]);
        let summary = input[2].as_str().unwrap_or_default();
        let entry = entry_with_summary(
            &playbook,
            &profile_of(&input[1]),
            summary,
            input[3].as_str(),
        );
        json!({
            "summaryMaxLength": summary_max_length(&playbook),
            "entryWithSummary": entry.ok(),
            "takesListLine": takes_list_line(&playbook),
            "takesRegistryDescription": takes_registry_description(&playbook),
        })
    })
}

#[test]
fn the_registry_entry_is_the_old_one() -> Result<(), GoldenError> {
    check(
        cases!("submissions/mcp-server-name"),
        |(url,): (Option<String>,)| mcp_server_name(url.as_deref()),
    )?;
    check(
        cases!("submissions/mcp-listing-url"),
        |(name,): (String,)| mcp_listing_url(&name),
    )?;
    check(
        cases!("submissions/mcp-registry-change"),
        |input: Vec<Value>| {
            let mut problems = Vec::new();
            let profile = profile_of(&input[0]);
            let exists = input[2].as_bool().unwrap_or(false);
            let change = mcp_registry_change(&profile, input[1].as_str(), exists, &mut problems);
            let mut written = json!({ "entry": change.entry, "file": change.file });
            if let Some(content) = change.content {
                written["content"] = json!(content);
            }
            if let Some(registry) = change.registry {
                written["registry"] = json!(registry);
            }
            json!({ "change": written, "problems": problems })
        },
    )
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct PrepareIn {
    playbook: Value,
    profile: Value,
    facts: FactSource,
    section: Option<String>,
    file: Option<TargetFile>,
    #[serde(default)]
    path_exists: Option<bool>,
    #[serde(default)]
    listed_in_search: Option<bool>,
    entry: Option<String>,
    now: String,
}

fn prepare(input: &PrepareIn) -> Value {
    let playbook = playbook_of(&input.playbook);
    let profile = profile_of(&input.profile);
    let asked = PrepareInput {
        playbook: &playbook,
        profile: &profile,
        kind: kind_of(&input.profile),
        facts: &input.facts,
        section: input.section.as_deref(),
        file: input.file.as_ref(),
        path_exists: input.path_exists.unwrap_or(false),
        listed_in_search: input.listed_in_search.unwrap_or(false),
        entry: input.entry.as_deref(),
        description: None,
        now: moment(&input.now),
    };
    let prepared = prepare_submission(&asked).expect("a checked playbook");
    serde_json::to_value(prepared).expect("JSON")
}

#[test]
fn a_prepared_change_and_its_hash_are_the_old_ones() -> Result<(), GoldenError> {
    check(
        cases!("submissions/prepare-submission"),
        |(input,): (PrepareIn,)| prepare(&input),
    )
}

#[test]
fn every_shipped_playbook_prepares_the_old_change() -> Result<(), GoldenError> {
    check(
        cases!("submissions/prepare-catalog"),
        |(input,): (PrepareIn,)| prepare(&input),
    )
}

#[derive(Deserialize)]
struct CatalogueIn {
    shipped: BTreeMap<String, Value>,
    #[serde(default)]
    operator: Vec<(String, Value)>,
    /// The setting with `{name}` for the absolute path of an operator file.
    #[serde(default)]
    extra: Option<String>,
}

fn operator_path(name: &str) -> String {
    format!("/operator/{name}")
}

fn load(input: &CatalogueIn) -> Result<Vec<String>, String> {
    let operator: BTreeMap<String, &Value> = input
        .operator
        .iter()
        .map(|(name, value)| (operator_path(name), value))
        .collect();
    let named = match &input.extra {
        Some(setting) => {
            let mut filled = setting.clone();
            for (name, _) in &input.operator {
                let stem = name.trim_end_matches(".json");
                filled = filled.replace(&format!("{{{stem}}}"), &operator_path(name));
            }
            operator_files(&filled).map_err(|error| error.to_string())?
        }
        None => input
            .operator
            .iter()
            .map(|(name, _)| operator_path(name))
            .collect(),
    };
    let mut paths: Vec<String> = input
        .shipped
        .keys()
        .filter(|name| is_playbook_file(name))
        .cloned()
        .collect();
    in_load_order(&mut paths);
    let mut sources: Vec<Source> = paths
        .iter()
        .map(|path| {
            let place = format!("<shipped>/{path}");
            match &input.shipped[path] {
                Value::String(text) => Source::text(place, text),
                value => Source::value(place, value.clone()),
            }
        })
        .collect();
    for path in named {
        let value = operator.get(&path).copied().cloned().unwrap_or(Value::Null);
        sources.push(Source::value(path, value));
    }
    let catalogue = Catalogue::load(sources).map_err(|error| error.to_string())?;
    Ok(catalogue.all().iter().map(|one| one.id.clone()).collect())
}

/// The cases of a golden file without those this port answers on purpose in another way.
fn without(cases: Cases<'_>, repaired: impl Fn(&Value) -> bool) -> (String, Vec<Value>) {
    let mut file: Value = serde_json::from_str(cases.text).expect("a golden file");
    let all = file["cases"].as_array().cloned().unwrap_or_default();
    let (left_out, kept): (Vec<Value>, Vec<Value>) =
        all.into_iter().partition(|case| repaired(case));
    file["cases"] = Value::Array(kept);
    (file.to_string(), left_out)
}

fn broken_json(case: &Value) -> bool {
    let error = case["error"].as_str().unwrap_or_default();
    error.contains(" in JSON at position ")
}

#[test]
fn the_catalogue_loads_in_order_with_the_old_refusals() -> Result<(), GoldenError> {
    let file = cases!("submissions/load-catalogue");
    let (kept, repaired) = without(file, broken_json);
    let kept = Cases {
        file: file.file,
        text: &kept,
    };
    check_refusals(kept, |(input,): (CatalogueIn,)| load(&input))?;
    // Repaired (spec 029, found on the way 6): broken JSON names its file.
    assert_eq!(repaired.len(), 2);
    for case in repaired {
        let input: CatalogueIn =
            serde_json::from_value(case["input"][0].clone()).expect("an input");
        let error = load(&input).expect_err("broken JSON stops the loading");
        assert!(
            error.starts_with("Invalid destination playbook <shipped>/"),
            "{error}"
        );
        assert!(error.contains(".json: "), "{error}");
    }
    Ok(())
}

#[test]
fn an_entry_is_handed_over_and_its_address_read_as_before() -> Result<(), GoldenError> {
    check(
        cases!("submissions/agent-steps"),
        |(change,): (PreparedChange,)| agent_steps(&change),
    )?;
    check(
        cases!("submissions/manual-link"),
        |(change,): (PreparedChange,)| manual_link(&change),
    )?;
    check(cases!("submissions/receipt-for"), |input: Vec<Value>| {
        let change: PreparedChange =
            serde_json::from_value(input[0].clone()).expect("a prepared change");
        let url = input[1].as_str().unwrap_or_default();
        let site = input.get(2).and_then(Value::as_str);
        match receipt_for(&change, url, site) {
            Ok(receipt) => json!(receipt),
            Err(sentence) => json!(sentence),
        }
    })?;
    check(
        cases!("submissions/same-receipt"),
        |(recorded, given): (Receipt, Receipt)| same_receipt(&recorded, &given),
    )?;
    check(
        cases!("submissions/on-site"),
        |(url, site): (String, String)| on_site(&url, &site),
    )
}

#[test]
fn a_list_names_the_lists_it_links_to_as_before() -> Result<(), GoldenError> {
    check(
        cases!("submissions/list-links"),
        |(content, own): (String, String)| linked_lists(&content, &own),
    )
}

/// The recording of the old page reader's tests.
const LISTING_READER: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../../tests/golden/extensions/old-listing-reader.json"
));

/// The calls of one old function in a recording of `tests/golden/extensions`, each with its input, its output and the
/// answers the old code read.
fn recorded_calls(text: &str, function: &str) -> Vec<(Value, Value, Value)> {
    let file: Value = serde_json::from_str(text).expect("the recording reads as JSON");
    let tests = file["tests"].as_array().cloned().unwrap_or_default();
    let calls = tests
        .iter()
        .flat_map(|test| test["calls"].as_array().cloned().unwrap_or_default());
    let of_function = calls.filter(|call| call["fn"] == function);
    let found: Vec<_> = of_function
        .map(|call| {
            (
                call["input"].clone(),
                call["output"].clone(),
                call["exchanges"].clone(),
            )
        })
        .collect();
    assert!(!found.is_empty(), "the recording holds calls of {function}");
    found
}

fn texts(value: &Value) -> Vec<String> {
    serde_json::from_value(value.clone()).expect("a list of texts")
}

#[test]
fn a_page_is_read_for_the_product_as_before() {
    for (input, output, _) in recorded_calls(LISTING_READER, "productAddresses") {
        let profile = &input[0];
        let found = product_addresses(
            profile["websiteUrl"].as_str(),
            profile["repositoryUrl"].as_str(),
        );
        assert_eq!(json!(found), output, "{input}");
    }
    for (input, output, _) in recorded_calls(LISTING_READER, "unqueried") {
        let found = unqueried(&texts(&input[0]), input[1].as_str().unwrap_or_default());
        assert_eq!(json!(found), output, "{input}");
    }
    for (input, output, _) in recorded_calls(LISTING_READER, "productLink") {
        let found = product_link(input[0].as_str().unwrap_or_default(), &texts(&input[1]));
        assert_eq!(json!(found), output, "{input}");
    }
    for (input, output, _) in recorded_calls(LISTING_READER, "indexable") {
        let found = indexable(input[0].as_str().unwrap_or_default(), input[1].as_str());
        assert_eq!(json!(found), output, "{input}");
    }
    let pages = recorded_calls(LISTING_READER, "ListingReader.prototype.page");
    let found_pages = pages
        .iter()
        .filter(|(_, output, _)| output["state"] == "found");
    let mut read = 0;
    for (input, output, exchanges) in found_pages {
        let last = exchanges
            .as_array()
            .and_then(|all| all.last())
            .expect("a found page was read");
        let answer = &last["answer"];
        let robots = answer["headers"]["x-robots-tag"].as_str();
        let addresses = input.get(3).map_or_else(Vec::new, texts);
        let page = read_page(
            answer["text"].as_str().unwrap_or_default(),
            robots,
            &texts(&input[2]),
            &addresses,
        );
        assert_eq!(json!(page), *output, "{input}");
        read += 1;
    }
    assert!(read > 0, "the recording holds pages that were found");
}
