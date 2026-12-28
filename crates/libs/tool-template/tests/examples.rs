// SPDX-License-Identifier: Apache-2.0
//! Every example gives, without any network, the call and the normal answer its file shows. The catalog checks the same
//! examples with its own reader, so the two readers agree.
#![allow(clippy::unwrap_used, reason = "a test stops at a file it cannot read")]

mod common;

use ever_pinler_catalog_api::Problem;
use ever_pinler_tool_template::{check_catalog, play, play_empty};
use serde_json::json;

use common::{catalog, changed};

#[test]
fn the_worked_example_of_the_catalog_has_no_problem() {
    assert_eq!(
        check_catalog(&catalog("worked-example")),
        Vec::<Problem>::new()
    );
}

#[test]
fn the_made_up_services_have_no_problem() {
    assert_eq!(check_catalog(&catalog("made-up")), Vec::<Problem>::new());
}

#[test]
fn every_example_gives_what_its_file_shows() {
    for name in ["worked-example", "made-up"] {
        let catalog = catalog(name);
        for tool in catalog.tools.values() {
            let provider = catalog.provider_of(tool).unwrap();
            let job = catalog.job_of(tool);
            let example = &catalog.examples[tool.example.as_deref().unwrap()];
            let played = play(provider, tool, job.as_deref(), example);
            assert_eq!(played.problems, Vec::<String>::new(), "{}", tool.id);
            assert_eq!(played.call.as_ref(), example.call.as_ref(), "{}", tool.id);
            assert_eq!(played.job.as_ref(), example.job.as_ref(), "{}", tool.id);
        }
    }
}

#[test]
fn an_example_of_nothing_found_counts_as_nothing_found() {
    let catalog = catalog("made-up");
    let tool = &catalog.tools["alpha.email-find"];
    let provider = catalog.provider_of(tool).unwrap();
    let example = &catalog.examples["examples/alpha/email-find-empty.json"];
    let job = catalog.job_of(tool);
    assert_eq!(
        play_empty(provider, tool, job.as_deref(), example).problems,
        Vec::<String>::new()
    );
    let found = &catalog.examples["examples/alpha/email-find.json"];
    assert_eq!(
        play_empty(provider, tool, job.as_deref(), found)
            .problems
            .len(),
        1
    );
}

#[test]
fn a_changed_answer_is_found_out() {
    let path = "examples/beta/company-search.json";
    let catalog = changed("made-up", path, |text| {
        text.replace("\"staff\": 3", "\"staff\": 4")
    });
    let problems = check_catalog(&catalog);
    assert_eq!(
        problems,
        [Problem::of_file(
            path,
            "job is not what the tool makes of it"
        )]
    );
}

#[test]
fn an_input_the_tool_does_not_take_is_found_out() {
    let path = "providers/alpha/tools/email-find.yaml";
    let catalog = changed("made-up", path, |text| {
        text.replace("${input.fullName}", "${input.name}")
    });
    let problems = check_catalog(&catalog);
    let message = "asks for input.name, which no input and no open field gives";
    assert!(
        problems.contains(&Problem::at(path, "request", message)),
        "{problems:?}"
    );
}

#[test]
fn an_expression_that_cannot_be_read_names_its_field() {
    let path = "providers/beta/tools/company-search.yaml";
    let catalog = changed("made-up", path, |text| {
        text.replace("total: meta.total", "total: \"meta.[\"")
    });
    let problems = check_catalog(&catalog);
    let fields: Vec<_> = problems
        .iter()
        .filter(|problem| problem.file == path)
        .collect();
    assert_eq!(fields.len(), 1, "{problems:?}");
    assert_eq!(fields[0].field.as_deref(), Some("answer.total"));
}

#[test]
fn an_origin_with_a_secret_is_refused() {
    let path = "providers/beta/provider.yaml";
    let catalog = changed("made-up", path, |text| {
        text.replace("${access.region}", "${access.password}")
    });
    let problems = check_catalog(&catalog);
    let message = "holds the secret field password";
    assert!(
        problems.contains(&Problem::at(path, "origin", message)),
        "{problems:?}"
    );
}

#[test]
fn a_word_list_of_the_service_is_used_by_its_name() {
    let provider = "providers/beta/provider.yaml";
    let tool = "providers/beta/tools/company-search.yaml";
    let files = common::folder("made-up").into_iter().map(|(path, text)| {
        let text = match path.as_str() {
            path if path == provider => {
                text.replace("terms:", "words:\n  countries: { GB: UK, DE: GER }\nterms:")
            }
            path if path == tool => text.replace("$words: { GB: UK }", "$words: countries"),
            _ => text,
        };
        (path, text)
    });
    let (catalog, problems) = ever_pinler_catalog_api::read_files(files);
    assert_eq!(problems, Vec::<Problem>::new());
    let tool = &catalog.tools["beta.company-search"];
    let provider = catalog.provider_of(tool).unwrap();
    let example = &catalog.examples["examples/beta/company-search.json"];
    let played = play(provider, tool, catalog.job_of(tool).as_deref(), example);
    let body = &played.call.unwrap()["body"];
    assert_eq!(
        body["filter"],
        json!({ "industry": "bakery", "country": "GER" })
    );
}
