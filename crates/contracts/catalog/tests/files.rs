// SPDX-License-Identifier: Apache-2.0
//! Reading the files of a catalog and the bundle made of them, and the errors that name the file and the field.
#![allow(clippy::unwrap_used, reason = "a test stops at a file it cannot read")]

use std::fs;
use std::path::Path;

use ever_pinler_catalog_api::{
    AddressOrigin, BundleError, Catalog, Currency, Gives, LARGEST_FILE, MailWord, Problem, check,
    is_job_id, read_bundle, read_files,
};

fn folder(name: &str) -> Vec<(String, String)> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/files")
        .join(name);
    let mut files = Vec::new();
    add_files(&root, &root, &mut files);
    files.sort();
    files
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

fn read(files: Vec<(String, String)>) -> Catalog {
    let (catalog, problems) = read_files(files);
    assert_eq!(problems, Vec::<Problem>::new());
    catalog
}

fn with(name: &str, path: &str, text: &str) -> Vec<(String, String)> {
    let mut files = folder(name);
    files.retain(|(known, _)| known != path);
    files.push((path.to_owned(), text.to_owned()));
    files
}

fn problems_of(files: Vec<(String, String)>) -> Vec<Problem> {
    let (catalog, mut problems) = read_files(files);
    problems.extend(check(&catalog));
    problems
}

fn field_of(problems: &[Problem], file: &str) -> Vec<Option<String>> {
    let found = problems.iter().filter(|problem| problem.file == file);
    found.map(|problem| problem.field.clone()).collect()
}

#[test]
fn the_worked_example_of_the_catalog_reads_without_a_problem() {
    let catalog = read(folder("worked-example"));
    assert_eq!(check(&catalog), Vec::<Problem>::new());
    assert_eq!(catalog.providers.len(), 1);
    assert_eq!(catalog.tools.len(), 4);
    assert_eq!(catalog.jobs.len(), 2);
    assert_eq!(catalog.recipes.len(), 1);
    assert_eq!(catalog.destinations.len(), 1);
    assert_eq!(catalog.assistant_packs.len(), 1);
    let recipe = &catalog.recipes["lead-list"];
    assert!(
        recipe
            .skill
            .as_deref()
            .is_some_and(|skill| !skill.is_empty())
    );
}

#[test]
fn three_made_up_services_read_without_a_problem() {
    let catalog = read(folder("made-up"));
    assert_eq!(check(&catalog), Vec::<Problem>::new());
    let names: Vec<&String> = catalog.providers.keys().collect();
    assert_eq!(names, ["alpha", "beta", "gamma"]);
    assert_eq!(catalog.tools.len(), 4);
    assert_eq!(catalog.tools_for("company.profile.search").count(), 2);
}

#[test]
fn the_bundle_the_catalog_writes_holds_what_its_files_hold() {
    let packed = fs::read(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/files/worked-example.v1.json.zst"),
    )
    .unwrap();
    let bundle = read_bundle(&packed).unwrap();
    assert_eq!(bundle.problems, Vec::<Problem>::new());
    let files = read(folder("worked-example"));
    let catalog = bundle.catalog;
    assert!(catalog.version.is_some());
    assert_eq!(catalog.providers, files.providers);
    assert_eq!(catalog.tools, files.tools);
    assert_eq!(catalog.jobs, files.jobs);
    assert_eq!(catalog.examples, files.examples);
    assert_eq!(catalog.recipes, files.recipes);
    assert_eq!(catalog.assistant_packs, files.assistant_packs);
    assert_eq!(catalog.destinations.len(), 1);
    assert_eq!(check(&catalog), Vec::<Problem>::new());
}

#[test]
fn a_bundle_that_is_not_packed_is_refused() {
    let refused = read_bundle(b"{\"format\": 1}");
    assert!(matches!(refused, Err(BundleError::NotPacked(_))));
}

#[test]
fn a_field_nobody_knows_is_named_with_its_file() {
    let path = "providers/beta/tools/company-search.yaml";
    let text = folder("made-up")
        .into_iter()
        .find(|(known, _)| known == path)
        .unwrap()
        .1;
    let text = text.replace(
        "answer:\n  form: json",
        "answer:\n  form: json\n  rowz: results",
    );
    let problems = problems_of(with("made-up", path, &text));
    let problem = problems
        .iter()
        .find(|problem| problem.file == path)
        .unwrap();
    assert_eq!(problem.field.as_deref(), Some("answer.rowz"));
    assert!(problem.message.contains("rowz"), "{problem:?}");
}

#[test]
fn a_service_says_where_it_has_the_addresses_of_persons_from() {
    let path = "providers/alpha/provider.yaml";
    let files = folder("made-up");
    let text = &files.iter().find(|(known, _)| known == path).unwrap().1;
    let catalog = read(files.clone());
    let told = catalog.providers["alpha"].people.as_ref().unwrap();
    assert_eq!(
        told.from,
        [AddressOrigin::PublicPages, AddressOrigin::Patterns]
    );
    assert_eq!(told.mail, MailWord::Allowed);
    assert_eq!(catalog.providers["beta"].people, None);

    let mistakes = [
        ("[publicPages, patterns]", "[]", "people.from"),
        (
            "[publicPages, patterns]",
            "[patterns, patterns]",
            "people.from",
        ),
        ("[publicPages, patterns]", "[somewhere]", "people.from[0]"),
        ("mail: allowed", "mail: maybe", "people.mail"),
        (
            "source: https://alpha.test/privacy",
            "source: nowhere",
            "people.source",
        ),
    ];
    for (right, wrong, field) in mistakes {
        assert!(text.contains(right), "{right}");
        let problems = problems_of(with("made-up", path, &text.replace(right, wrong)));
        let fields = field_of(&problems, path);
        assert_eq!(fields, [Some(field.to_owned())], "{wrong}");
    }
}

#[test]
fn a_value_of_the_wrong_kind_is_named_with_its_field() {
    let path = "providers/alpha/tools/account.yaml";
    let text = folder("made-up")
        .into_iter()
        .find(|(known, _)| known == path)
        .unwrap()
        .1;
    let problems = problems_of(with(
        "made-up",
        path,
        &text.replace("effect: read", "effect: maybe"),
    ));
    assert_eq!(field_of(&problems, path), [Some("effect".to_owned())]);
}

#[test]
fn yes_is_no_boolean() {
    let path = "providers/alpha/tools/account.yaml";
    let text = folder("made-up")
        .into_iter()
        .find(|(known, _)| known == path)
        .unwrap()
        .1;
    let text = text.replace("effect: read", "effect: read\npersonal: yes");
    let problems = problems_of(with("made-up", path, &text));
    assert_eq!(field_of(&problems, path), [Some("personal".to_owned())]);
}

#[test]
fn a_file_above_the_largest_size_is_refused_unread() {
    let path = "providers/alpha/tools/account.yaml";
    let text = format!("# {}\n", "x".repeat(LARGEST_FILE));
    let problems = problems_of(with("made-up", path, &text));
    let problem = problems
        .iter()
        .find(|problem| problem.file == path)
        .unwrap();
    assert!(problem.message.contains("KB"), "{problem:?}");
}

#[test]
fn a_tool_in_the_folder_of_another_service_is_refused() {
    let path = "providers/alpha/tools/account.yaml";
    let text = folder("made-up")
        .into_iter()
        .find(|(known, _)| known == path)
        .unwrap()
        .1;
    let problems = problems_of(with("made-up", "providers/beta/tools/account.yaml", &text));
    assert!(
        problems
            .iter()
            .any(|problem| problem.file == "providers/beta/tools/account.yaml"),
        "{problems:?}"
    );
}

#[test]
fn a_tool_does_a_job_or_describes_its_own_answer() {
    let path = "providers/alpha/tools/account.yaml";
    let text = folder("made-up")
        .into_iter()
        .find(|(known, _)| known == path)
        .unwrap()
        .1;
    let both = text.replace("gives: one", "does: email.find\ngives: one");
    let problems = problems_of(with("made-up", path, &both));
    assert!(
        field_of(&problems, path).contains(&Some("does".to_owned())),
        "{problems:?}"
    );
    let neither = text.replace("gives: one\n", "");
    let problems = problems_of(with("made-up", path, &neither));
    assert!(
        field_of(&problems, path).contains(&Some("gives".to_owned())),
        "{problems:?}"
    );
    let catalog = read(folder("made-up"));
    let account = &catalog.tools["alpha.account"];
    let own = catalog.job_of(account).unwrap();
    assert_eq!(own.gives, Gives::One);
    assert_eq!(own.output.required, ["credits"]);
}

#[test]
fn the_names_of_jobs_are_two_to_four_words() {
    assert!(is_job_id("email.find"));
    assert!(is_job_id("company.funding.new"));
    assert!(is_job_id("people.email.work.find"));
    assert!(!is_job_id("email"));
    assert!(!is_job_id("a.b.c.d.e"));
    assert!(!is_job_id("email.find-all"));
    assert!(!is_job_id("Email.find"));
}

#[test]
fn a_tool_without_its_example_is_named() {
    let path = "providers/gamma/tools/list-build.yaml";
    let text = folder("made-up")
        .into_iter()
        .find(|(known, _)| known == path)
        .unwrap()
        .1;
    let text = text.replace("example: examples/gamma/list-build.json\n", "");
    let problems = problems_of(with("made-up", path, &text));
    assert!(
        field_of(&problems, path).contains(&Some("example".to_owned())),
        "{problems:?}"
    );
    let unused = problems
        .iter()
        .any(|problem| problem.file == "examples/gamma/list-build.json");
    assert!(unused, "{problems:?}");
}

#[test]
fn a_price_is_in_one_currency() {
    let path = "providers/alpha/tools/email-find.yaml";
    let text = folder("made-up")
        .into_iter()
        .find(|(known, _)| known == path)
        .unwrap()
        .1;
    let euros = text.replace("usd: 0.02", "eur: 0.02");
    let catalog = read(with("made-up", path, &euros));
    let price = &catalog.tools["alpha.email-find"].price.0[0];
    let money = price.money().unwrap();
    assert_eq!((money.amount, money.currency), (0.02, Currency::Eur));
    assert_eq!(price.usd, None, "nothing is converted by hand");
    assert_eq!(problems_of(with("made-up", path, &euros)), Vec::new());
    let both = text.replace("usd: 0.02", "usd: 0.02, gbp: 0.02");
    let problems = problems_of(with("made-up", path, &both));
    assert_eq!(field_of(&problems, path), [Some("price".to_owned())]);
    let unit = text.replace(
        "amount: 1, unit: credit, usd: 0.02",
        "amount: 2, unit: GBP, gbp: 3",
    );
    let problems = problems_of(with("made-up", path, &unit));
    assert_eq!(field_of(&problems, path), [Some("price.gbp".to_owned())]);
}

#[test]
fn a_server_a_person_names_comes_from_an_open_field_that_must_be_filled() {
    let path = "providers/beta/provider.yaml";
    let text = folder("made-up")
        .into_iter()
        .find(|(known, _)| known == path)
        .unwrap()
        .1;
    let own = text
        .replace(
            "origin: https://${access.region}.beta.test/api",
            "origin: ${access.server}",
        )
        .replace(
            "    - { id: login,",
            "    - { id: server, label: Server, secret: false, format: origin }\n    - { id: login,",
        );
    assert_eq!(
        field_of(&problems_of(with("made-up", path, &own)), path),
        Vec::<Option<String>>::new()
    );
    for wrong in [
        own.replace("format: origin }", "format: origin, optional: true }"),
        own.replace(
            "label: Server, secret: false",
            "label: Server, secret: true",
        ),
        own.replace(", format: origin }", " }"),
    ] {
        let problems = problems_of(with("made-up", path, &wrong));
        assert_eq!(
            field_of(&problems, path),
            [Some("origin".to_owned())],
            "{problems:?}"
        );
    }
}
