// SPDX-License-Identifier: Apache-2.0
//! The files of `data/kinds` against the catalog this repository keeps: each job and each field exists, each field of an
//! answer has its place, and each sentence can be said.
#![allow(
    clippy::unwrap_used,
    clippy::panic,
    reason = "a test stops at a file it cannot read"
)]

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

use ever_pinler_catalog_api::{Catalog, Job, Per, read_bundle};
use ever_pinler_mod_signals::kind::{
    About, Ask, FILES, Field, Figures, Kind, OneOrMore, OurWords, Read, Reader, Tools, When, places,
};
use ever_pinler_mod_signals::post_link::{self, PostLinks};
use regex::Regex;
use serde_json::Value;
use url::Url;

/// What our reader of pages answers with.
const PAGE: [&str; 6] = [
    "address",
    "read-on",
    "gone-since",
    "lines",
    "price-before",
    "price-now",
];

fn data() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("data")
}

fn kinds() -> Vec<Kind> {
    FILES
        .iter()
        .map(|(name, text)| {
            let kind = Kind::read(text).unwrap_or_else(|error| panic!("{name}: {error}"));
            assert_eq!(kind.kind, *name, "the kind has the name of its file");
            kind
        })
        .collect()
}

fn catalog() -> Catalog {
    let kept = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../../catalog")
        .join("pinler-catalog.json.zst");
    read_bundle(&fs::read(kept).unwrap()).unwrap().catalog
}

fn job(catalog: &Catalog, id: &str) -> Job {
    catalog
        .jobs
        .get(id)
        .unwrap_or_else(|| panic!("the catalog has no job {id}"))
        .clone()
}

/// Every read with a name for a message.
fn reads(kinds: &[Kind]) -> Vec<(String, &Kind, &Read)> {
    kinds
        .iter()
        .flat_map(|kind| {
            kind.reads.iter().enumerate().map(move |(place, read)| {
                let from = read
                    .job
                    .clone()
                    .unwrap_or_else(|| format!("{:?}", read.with));
                (
                    format!("{}, read {} ({from})", kind.kind, place + 1),
                    kind,
                    read,
                )
            })
        })
        .collect()
}

/// Our name and the field of the answer, one line for each field a read keeps, counts, compares, searches or drops.
fn named(read: &Read) -> Vec<(&'static str, String)> {
    let whose = read.whose.iter();
    let whose = whose.flat_map(|whose| whose.site.iter().chain(&whose.name));
    let gives = read.gives.values().flat_map(OneOrMore::all);
    let counts = read.counts.values().filter(|field| *field != "rows");
    (gives.map(|field| ("gives", field.clone())))
        .chain(counts.map(|field| ("counts", field.clone())))
        .chain(whose.map(|field| ("whose", field.clone())))
        .chain(
            read.looks_in
                .iter()
                .map(|field| ("looks-in", field.clone())),
        )
        .chain(
            read.leave_out
                .iter()
                .map(|field| ("leave-out", field.clone())),
        )
        .collect()
}

#[test]
fn every_file_of_the_folder_is_a_kind() {
    let found: BTreeSet<String> = fs::read_dir(data().join("kinds"))
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .map(|path| path.file_stem().unwrap().to_str().unwrap().to_owned())
        .collect();
    let listed: BTreeSet<String> = FILES.iter().map(|(name, _)| (*name).to_owned()).collect();
    assert_eq!(found, listed);
    for kind in kinds() {
        assert_eq!(kind.version, 1, "{}", kind.kind);
        assert!(!kind.about.is_empty() && !kind.reads.is_empty());
    }
}

#[test]
fn every_job_and_every_question_to_it_exists() {
    let kinds = kinds();
    let catalog = catalog();
    for (name, kind, read) in reads(&kinds) {
        let own = matches!(read.with, Reader::Page | Reader::OwnNumbers);
        assert_eq!(
            read.job.is_none(),
            own,
            "{name}: a job, or a reader without one"
        );
        assert!(
            read.about.iter().all(|about| kind.about.contains(about)),
            "{name}: is read for something the kind is not about"
        );
        if let Some(every) = read.every {
            assert!(every > kind.every, "{name}: is not seldomer than the watch");
        }
        let Some(id) = &read.job else { continue };
        let job = job(&catalog, id);
        for field in read.ask.keys() {
            assert!(
                job.input.properties.contains(field),
                "{name}: {id} is not asked {field}"
            );
        }
        for field in &job.input.required {
            assert!(read.ask.contains_key(field), "{name}: {id} needs {field}");
        }
        if read.with != Reader::Toolbox {
            continue;
        }
        let tools: Vec<_> = catalog.tools_for(id).collect();
        let free = tools
            .iter()
            .filter(|tool| tool.price.0.iter().all(|price| price.per == Per::Free))
            .count();
        if read.tools == Tools::Free {
            assert!(free > 0, "{name}: no free tool does {id}");
        }
    }
}

/// A new field of the catalog is in no list of a kind, so this fails until somebody says what happens to it.
#[test]
fn every_field_of_an_answer_has_one_place() {
    let kinds = kinds();
    let catalog = catalog();
    let mut wrong = Vec::new();
    for (name, _, read) in reads(&kinds) {
        let has: BTreeSet<String> = match (&read.job, read.with) {
            (Some(id), _) => job(&catalog, id)
                .output
                .properties
                .names()
                .map(str::to_owned)
                .collect(),
            (None, Reader::Page) => PAGE.map(str::to_owned).into(),
            _ => BTreeSet::new(),
        };
        let mut placed: BTreeMap<String, Vec<&str>> = BTreeMap::new();
        for (list, field) in named(read) {
            placed.entry(field).or_default().push(list);
        }
        for (field, lists) in &placed {
            if !has.contains(field) {
                wrong.push(format!("{name}: the answer has no {field}"));
            }
            if lists.len() > 1 {
                wrong.push(format!("{name}: {field} stands in {}", lists.join(" and ")));
            }
        }
        for field in has.iter().filter(|field| !placed.contains_key(*field)) {
            wrong.push(format!("{name}: nobody says what happens to {field}"));
        }
    }
    assert_eq!(wrong, Vec::<String>::new());
}

/// What is about a person in the answers of these jobs never gets a name of ours, and what may name one is not kept.
#[test]
fn nothing_about_a_person_is_kept() {
    const PERSON: [&str; 9] = [
        "author",
        "investors",
        "leadInvestors",
        "maker",
        "reply",
        "proof",
        "description",
        "summary",
        "notes",
    ];
    let kinds = kinds();
    for (name, _, read) in reads(&kinds) {
        for (our, fields) in &read.gives {
            for field in fields.all() {
                assert!(
                    !PERSON.contains(&field.as_str()),
                    "{name}: {our:?} keeps {field}"
                );
            }
        }
    }
    for kind in &kinds {
        let texts = kind
            .reads
            .iter()
            .any(|read| read.gives.contains_key(&Field::Text));
        assert_eq!(
            texts,
            kind.text.is_some(),
            "{}: a text has an end",
            kind.kind
        );
        if let Some(text) = kind.text {
            assert!(text.at_most <= 200 && text.days <= 90, "{}", kind.kind);
        }
    }
    let with_text: Vec<_> = kinds.iter().filter(|kind| kind.text.is_some()).collect();
    assert_eq!(
        with_text.len(),
        1,
        "only a question in public keeps a piece of text"
    );
}

/// A person can buy a company, and an answer calls both by their name. Only a company has a site beside it.
#[test]
fn a_name_of_a_company_is_kept_only_with_its_site() {
    let kinds = kinds();
    let mut names = 0;
    for (name, _, read) in reads(&kinds) {
        for (our, site) in [
            (Field::Target, Field::TargetSite),
            (Field::Buyer, Field::BuyerSite),
        ] {
            if read.gives.contains_key(&our) {
                let beside = read.only_with.get(&our).map(std::slice::from_ref);
                let wanted = read.gives.get(&site).map(OneOrMore::all);
                assert!(beside.is_some(), "{name}: {our:?} is kept alone");
                assert_eq!(beside, wanted, "{name}: {our:?}");
                names += 1;
            }
        }
        for our in read.only_with.keys() {
            assert!(
                read.gives.contains_key(our),
                "{name}: {our:?} is never kept"
            );
        }
    }
    assert_eq!(names, 2, "both sides of a purchase");
}

#[test]
fn every_finding_can_be_told_from_another_and_has_an_address() {
    let kinds = kinds();
    for (name, kind, read) in reads(&kinds) {
        let numbers = !read.counts.is_empty() || read.with == Reader::OwnNumbers;
        assert_eq!(
            read.same.is_empty(),
            numbers,
            "{name}: marks belong to findings"
        );
        for part in read.same.iter().flatten() {
            let kept = match part.field() {
                Some(field) => read.gives.contains_key(&field),
                None => kind.words != OurWords::None,
            };
            assert!(kept, "{name}: {part:?} is not kept");
        }
        if !numbers {
            assert!(read.same.iter().all(|line| !line.is_empty()), "{name}");
            assert!(read.gives.contains_key(&Field::Link), "{name}: no address");
        }
        for measure in read.counts.keys() {
            assert!(
                kind.measures.contains_key(measure),
                "{name}: {measure} has no title"
            );
        }
        for told in &read.tells {
            assert!(
                kind.tells.contains_key(told),
                "{name}: {told} has no sentence"
            );
        }
        for places in read.ask.values().map(asked) {
            for place in places {
                assert!(can_ask(&place, read), "{name}: nobody knows {{{place}}}");
            }
        }
    }
    for kind in &kinds {
        for told in kind.tells.keys() {
            assert!(
                kind.reads.iter().any(|read| read.tells.contains(told)),
                "{}: nothing tells {told}",
                kind.kind
            );
        }
        for measure in kind.measures.keys() {
            assert!(
                kind.reads
                    .iter()
                    .any(|read| read.counts.contains_key(measure)),
                "{}: nothing counts {measure}",
                kind.kind
            );
        }
        assert_eq!(kind.reads[0].when, When::Always, "{}", kind.kind);
    }
}

/// A tool that gives no address, or nothing that tells two findings apart, would cost money for nothing.
#[test]
fn a_tool_can_give_what_each_read_needs() {
    let kinds = kinds();
    let catalog = catalog();
    for (name, _, read) in reads(&kinds) {
        let (Some(id), Reader::Toolbox) = (&read.job, read.with) else {
            continue;
        };
        let tools: Vec<_> = catalog.tools_for(id).collect();
        let has_address = |about: &About| !matches!(about, About::Company | About::Topic);
        let fits = |tool: &&ever_pinler_catalog_api::Tool| {
            let answer = tool.answer.job.as_ref().and_then(Value::as_object);
            let fields_of_it: BTreeSet<&str> = answer
                .iter()
                .flat_map(|fields| fields.keys().map(String::as_str))
                .collect();
            let gives = |field: Field| {
                let fields = read.gives.get(&field).map(OneOrMore::all);
                fields.is_some_and(|fields| {
                    fields.iter().any(|one| fields_of_it.contains(one.as_str()))
                })
            };
            let counted = read.counts.values();
            (gives(Field::Link) || read.about.iter().all(has_address) || !read.counts.is_empty())
                && (read.same.is_empty()
                    || read
                        .same
                        .iter()
                        .any(|line| line.iter().all(|part| part.field().is_none_or(gives))))
                && counted
                    .filter(|field| *field != "rows")
                    .all(|field| fields_of_it.contains(field.as_str()))
        };
        if !tools.is_empty() {
            assert!(tools.iter().any(fits), "{name}: no tool gives enough");
        }
    }
}

fn asked(ask: &Ask) -> Vec<String> {
    let texts = match ask {
        Ask::Number(_) => Vec::new(),
        Ask::Text(text) => vec![text.clone()],
        Ask::List(texts) => texts.clone(),
    };
    texts
        .iter()
        .flat_map(|text| places(text).map(str::to_owned).collect::<Vec<_>>())
        .collect()
}

/// What is known of the watched thing before anybody is asked. `since`, `country` and `words` are known for each.
fn can_ask(place: &str, read: &Read) -> bool {
    read.about.iter().all(|about| match place {
        "since" | "country" => true,
        "site" | "company" | "board" => *about == About::Company,
        "feed" => matches!(about, About::Company | About::Repository),
        "repository" => *about == About::Repository,
        "registry" | "package" => *about == About::Package,
        "store" | "app" => *about == About::App,
        "review-site" | "business" => *about == About::Product,
        "address" | "part" => *about == About::Page,
        "words" | "network" => matches!(about, About::Company | About::Topic),
        "place" => *about == About::Topic,
        _ => false,
    })
}

/// The places that have a value in each finding: the thing, how many, and what the job always answers or a mark needs.
fn always(kind: &Kind, told: &str, catalog: &Catalog) -> BTreeSet<String> {
    let mut all: Option<BTreeSet<String>> = None;
    for read in kind
        .reads
        .iter()
        .filter(|read| read.tells.iter().any(|name| name == told))
    {
        let required = read
            .job
            .as_ref()
            .map_or_else(Vec::new, |id| job(catalog, id).output.required);
        let known = read.gives.iter().filter(|(our, fields)| {
            let alone = !read.only_with.contains_key(our);
            alone && fields.all().iter().any(|field| required.contains(field))
                || read
                    .same
                    .iter()
                    .all(|line| line.iter().any(|part| part.field() == Some(**our)))
        });
        let mut here: BTreeSet<String> = known.map(|(our, _)| our_name(*our)).collect();
        here.insert("n".to_owned());
        if !read.about.contains(&About::Own) {
            here.insert("thing".to_owned());
        }
        if kind.words == OurWords::Must {
            here.extend(["words", "word"].map(str::to_owned));
        }
        if read.same.is_empty() {
            here.extend(["title", "value"].map(str::to_owned));
            match told {
                "line-crossed" => {}
                "moves-again" => here.extend(["new", "quiet"].map(str::to_owned)),
                "rises" => here.extend(["days"].map(str::to_owned)),
                _ => here.extend(["new"].map(str::to_owned)),
            }
        }
        all = Some(match all {
            None => here,
            Some(before) => before.intersection(&here).cloned().collect(),
        });
    }
    all.unwrap_or_default()
}

fn our_name(field: Field) -> String {
    let text = format!("{field:?}");
    let mut name = String::new();
    for letter in text.chars() {
        if letter.is_ascii_uppercase() && !name.is_empty() {
            name.push('-');
        }
        name.push(letter.to_ascii_lowercase());
    }
    name
}

/// The places a sentence of `told` may have.
fn possible(kind: &Kind, told: &str, catalog: &Catalog) -> BTreeSet<String> {
    let mut all = always(kind, told, catalog);
    for read in kind
        .reads
        .iter()
        .filter(|read| read.tells.iter().any(|name| name == told))
    {
        all.extend(read.gives.keys().map(|field| our_name(*field)));
    }
    if matches!(told, "more" | "far-more" | "own-jump") {
        all.insert("usual".to_owned());
    }
    if told == "line-crossed" {
        all.extend(["below", "above"].map(str::to_owned));
    }
    all
}

#[test]
fn every_happening_has_sentences_that_can_always_be_said() {
    let catalog = catalog();
    let guess = Regex::new(
        r"(?i)\b(may|maybe|might|could|probably|perhaps|seems?|likely|vielleicht|wahrscheinlich|vermutlich|scheint|könnten?|dürften?|wohl|möglicherweise)\b",
    )
    .unwrap();
    for kind in kinds() {
        for (told, happening) in &kind.tells {
            let name = format!("{}, {told}", kind.kind);
            assert!((1..=5).contains(&happening.weight), "{name}");
            let (always, possible) = (
                always(&kind, told, &catalog),
                possible(&kind, told, &catalog),
            );
            let (en, de) = (&happening.sentences.en, &happening.sentences.de);
            assert_eq!(
                (en.one.len(), en.many.len()),
                (de.one.len(), de.many.len()),
                "{name}"
            );
            for list in [&en.one, &en.many, &de.one, &de.many] {
                for (sentence, last) in list.iter().zip((0..list.len()).rev()) {
                    assert!(!guess.is_match(sentence), "{name} guesses: {sentence}");
                    for place in places(sentence) {
                        let known = if last == 0 { &always } else { &possible };
                        assert!(known.contains(place), "{name}: {{{place}}} in: {sentence}");
                    }
                }
                assert!(!list.is_empty(), "{name}");
            }
            for (en, de) in en
                .one
                .iter()
                .zip(&de.one)
                .chain(en.many.iter().zip(&de.many))
            {
                let of = |text| places(text).map(str::to_owned).collect::<BTreeSet<_>>();
                assert_eq!(
                    of(en),
                    of(de),
                    "{name}: the languages tell different things"
                );
            }
        }
    }
}

#[test]
fn only_a_line_is_watched_on_a_mark() {
    for kind in kinds() {
        for (name, measure) in &kind.measures {
            assert_eq!(
                measure.new.is_none(),
                measure.figures == Figures::Mark,
                "{name}"
            );
        }
    }
}

/// The files that editors read beside the data. They are written from the types.
#[test]
fn the_schemas_are_those_of_the_types() {
    let schemas = [
        ("kinds.schema.json", schemars::schema_for!(Kind)),
        ("post-links.schema.json", schemars::schema_for!(PostLinks)),
    ];
    for (name, schema) in schemas {
        let mut wanted = serde_json::to_string_pretty(&schema).unwrap();
        wanted.push('\n');
        let file = data().join(name);
        if !file.exists() {
            fs::write(&file, &wanted).unwrap();
            panic!("{name} was written: read it, commit it and run the test again");
        }
        let kept = fs::read_to_string(&file).unwrap().replace("\r\n", "\n");
        assert!(
            kept == wanted,
            "{name} differs: delete it and run the test again to write it"
        );
    }
}

#[test]
fn a_name_that_is_not_known_is_a_mistake() {
    let text = FILES[0].1;
    assert!(Kind::read(text).is_ok());
    let with_author = text.replacen("title: title,", "title: title, author: author,", 1);
    assert_ne!(with_author, text);
    assert!(
        Kind::read(&with_author).is_err(),
        "there is no name for a person"
    );
}

fn address_of(links: &PostLinks, network: &str, address: &str) -> Option<String> {
    let address = Url::parse(address).ok()?;
    let host = address.host_str()?;
    let host = host.strip_prefix("www.").unwrap_or(host).to_owned();
    let network = links
        .networks
        .iter()
        .find(|known| known.network == network && known.hosts.contains(&host))?;
    let rest = &address[url::Position::BeforePath..url::Position::AfterQuery];
    network.takes.iter().find_map(|pattern| {
        let id = Regex::new(pattern).unwrap().captures(rest)?["id"].to_owned();
        Some(network.gives.replace("{id}", &id))
    })
}

#[test]
fn the_address_of_a_post_has_no_handle() {
    let links = PostLinks::read(post_link::FILE).unwrap();
    let cases: Value = serde_json::from_str(include_str!("post-links.json")).unwrap();
    let mut seen = BTreeSet::new();
    for case in cases.as_array().unwrap() {
        let (network, address) = (
            case["network"].as_str().unwrap(),
            case["address"].as_str().unwrap(),
        );
        let kept = address_of(&links, network, address);
        assert_eq!(kept.as_deref(), case["kept"].as_str(), "{address}");
        if let Some(kept) = kept {
            assert!(
                !kept.contains("made-up") && !kept.contains("made_up"),
                "{kept}"
            );
            assert_eq!(
                address_of(&links, network, &kept).as_ref(),
                Some(&kept),
                "it stays as it is"
            );
            seen.insert(network.to_owned());
        }
    }
    let listed: BTreeSet<_> = links
        .networks
        .iter()
        .map(|known| known.network.clone())
        .collect();
    assert_eq!(seen, listed, "each network has an address that is kept");

    let catalog = catalog();
    let search = job(&catalog, "social.search");
    let networks = serde_json::to_value(search.input.properties.get("network").unwrap()).unwrap();
    for network in listed {
        assert!(
            networks.to_string().contains(&format!("\"{network}\"")),
            "{network}"
        );
    }
}
