// SPDX-License-Identifier: Apache-2.0
//! The robots tools answer what the old functions answered.

use std::convert::Infallible;

use ever_pinler_golden_cases::{CaseText, GoldenError, cases, check, check_calls, with_digests};
use ever_pinler_robots_report::{
    DEFAULT_CRAWLERS, Report, TEMPLATES, TooMuchWork, generate, parse, report, verdict,
};
use serde::Deserialize;
use serde_json::{Map, Value, json};

/// What the old report took: a text, and lists that may be missing.
#[derive(Deserialize)]
struct Asked {
    text: CaseText,
    #[serde(default)]
    paths: Vec<String>,
    #[serde(default)]
    crawlers: Vec<String>,
}

impl Asked {
    fn answered(self, made: &[String]) -> Result<Report, TooMuchWork> {
        report(&self.text.among(made), &self.paths, &self.crawlers)
    }
}

/// The words the generator of the cases writes into a file: one name in eight scripts.
const SCRIPTS: [(&str, &str); 8] = [
    ("cyrillic", "Робот для салона"),
    ("greek", "Ρομπότ για κομμωτήριο"),
    ("arabic", "روبوت للصالون"),
    ("hebrew", "רובוט למספרה"),
    ("devanagari", "सैलून के लिए रोबोट"),
    ("han", "美容室のロボット"),
    ("hangul", "미용실 로봇"),
    ("thai", "หุ่นยนต์ร้านเสริมสวย"),
];

fn file_in_eight_scripts() -> String {
    let block = |(name, words): (&str, &str)| {
        let encoded: String = words.bytes().map(coded).collect();
        format!(
            "# {words}\nUser-agent: *\nDisallow: /{name}/{words}\nSitemap: https://example.com/{encoded}.xml"
        )
    };
    let blocks: Vec<String> = SCRIPTS.into_iter().map(block).collect();
    blocks.join("\n")
}

fn coded(byte: u8) -> String {
    if byte.is_ascii_alphanumeric() {
        return char::from(byte).to_string();
    }
    format!("%{byte:02X}")
}

#[test]
fn reports() -> Result<(), GoldenError> {
    let made = [file_in_eight_scripts()];
    check(cases!("public-tools/robots-report"), |(asked,): (Asked,)| {
        with_digests(json!(asked.answered(&made).unwrap()))
    })
}

#[test]
fn verdicts_of_one_crawler_on_one_path() -> Result<(), GoldenError> {
    check(
        cases!("public-tools/robots-verdict"),
        |(text, crawler, path): (String, Option<String>, Option<String>)| {
            let crawler = crawler.unwrap_or_default();
            verdict(&parse(&text), &crawler, &path.unwrap_or_default())
        },
    )
}

#[test]
fn written_files_read_back() -> Result<(), GoldenError> {
    check(
        cases!("public-tools/robots-generate"),
        |(form,): (Value,)| {
            let text = generate(&form);
            json!({ "text": text, "readBack": parse(&text) })
        },
    )
}

#[test]
fn templates_and_default_crawlers() -> Result<(), GoldenError> {
    check(cases!("public-tools/robots-templates"), |_: Value| {
        let templates = TEMPLATES.iter();
        let templates: Map<String, Value> = templates
            .map(|template| (template.key.to_owned(), json!(template)))
            .collect();
        // A constant is frozen by the language.
        json!({ "defaultCrawlers": DEFAULT_CRAWLERS, "robotsTemplates": templates, "frozen": true })
    })
}

/// A part of a long text: a text, a text many times, or numbered texts with something between them.
#[derive(Deserialize)]
#[serde(untagged)]
enum Piece {
    Text(CaseText),
    Repeated(CaseText, usize),
}

#[test]
fn files_around_the_limit_of_500_kib() -> Result<(), GoldenError> {
    let made = [format!("# {}\n", "x".repeat(1000))];
    check(
        cases!("public-tools/robots-large"),
        |(pieces,): (Vec<Piece>,)| {
            let written = pieces.into_iter().map(|piece| match piece {
                Piece::Text(text) => text.among(&made),
                Piece::Repeated(text, times) => text.among(&made).repeat(times),
            });
            let text: String = written.collect();
            with_digests(json!(parse(&text)))
        },
    )
}

#[test]
fn every_report_of_the_old_tests() -> Result<(), GoldenError> {
    let old = cases!("public-tools/text-old-tests");
    check_calls(old, "robotsReport", |(asked,): (Asked,)| {
        asked.answered(&[])
    })?;
    check_calls(old, "generateRobots", |(form,): (Value,)| {
        Ok::<_, Infallible>(generate(&form))
    })
}

#[test]
fn a_report_keeps_the_order_of_its_members() {
    let asked = |text: &str| {
        report(
            text,
            &["/a".to_owned(), "/".to_owned()],
            &["Slotbot".to_owned()],
        )
        .unwrap()
    };
    let text = "User-agent: *\nCrawl-delay: 2\nDisallow: /a\nSitemap: https://example.com/s.xml\nNoindex: /b";
    let file: Value = serde_json::from_str(cases!("public-tools/text-member-order").text).unwrap();
    let old = file["cases"][0]["output"].as_str().unwrap();
    assert_eq!(serde_json::to_string(&asked(text)).unwrap(), old);
}
