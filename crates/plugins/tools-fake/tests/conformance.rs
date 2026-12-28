// SPDX-License-Identifier: Apache-2.0
//! The fake keeps the rules of every tool runner, over the three made-up services.
#![allow(clippy::unwrap_used, reason = "a test stops at a file it cannot read")]

use std::fs;
use std::path::Path;
use std::sync::Arc;

use ever_pinler_catalog_api::{Catalog, Place, Problem, Rates, read_files};
use ever_pinler_core::async_trait;
use ever_pinler_plugin_api::plugin::{Plugin, registration_problems};
use ever_pinler_plugin_tools_fake::ToolsFake;
use ever_pinler_tool_runner_api::testing::conformance::{self, Bench, Case, Expected};
use ever_pinler_tool_runner_api::{Keys, REFUSED, RunRequest, ToolRunner};
use serde_json::{Map, Value, json};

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

fn made_up() -> Catalog {
    let root =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../contracts/catalog/tests/files/made-up");
    let mut files = Vec::new();
    add_files(&root, &root, &mut files);
    let (catalog, problems) = read_files(files);
    assert_eq!(problems, Vec::<Problem>::new());
    catalog
}

fn request(catalog: &Catalog, tool: &str, input: Value, open: Value) -> RunRequest {
    let tool = catalog.tools[tool].clone();
    let provider = catalog.provider_of(&tool).unwrap().clone();
    let as_map = |value: Value| -> Map<String, Value> { serde_json::from_value(value).unwrap() };
    RunRequest {
        job: catalog.job_of(&tool).map(std::borrow::Cow::into_owned),
        provider,
        tool,
        input: as_map(input),
        open: as_map(open),
        keys: Keys::default(),
        place: Place::First,
        keep_raw: false,
        rates: Rates::default(),
    }
}

struct FakeBench(Catalog);

#[async_trait]
impl Bench for FakeBench {
    fn runner(&self) -> Arc<dyn ToolRunner> {
        ToolsFake::new(self.0.clone()).runner()
    }

    fn cases(&self) -> Vec<Case> {
        let catalog = &self.0;
        let example = |path: &str| catalog.examples[path].clone();
        let email = example("examples/alpha/email-find.json");
        let empty = example("examples/alpha/email-find-empty.json");
        let search = example("examples/beta/company-search.json");
        let list = example("examples/gamma/list-build.json");
        let eu = json!({ "region": "eu" });
        let mut raw = request(catalog, "alpha.email-find", json!(email.input), json!({}));
        raw.keep_raw = true;
        vec![
            Case::new(
                "a work email",
                request(catalog, "alpha.email-find", json!(email.input), json!({})),
                Expected::Found(email.job.clone()),
            ),
            Case::new(
                "with what the service sent",
                raw,
                Expected::Found(email.job),
            ),
            Case::new(
                "nobody there",
                request(catalog, "alpha.email-find", json!(empty.input), json!({})),
                Expected::Nothing,
            ),
            Case::new(
                "a page of companies",
                request(catalog, "beta.company-search", json!(search.input), eu),
                Expected::Found(search.job),
            ),
            Case::new(
                "a region that leads elsewhere",
                request(
                    catalog,
                    "beta.company-search",
                    json!(search.input),
                    json!({ "region": "evil.test/x" }),
                ),
                Expected::Fails(REFUSED),
            ),
            Case::new(
                "a long list",
                request(catalog, "gamma.list-build", json!(list.input), json!({})),
                Expected::Working,
            )
            .then(Expected::Found(list.job)),
        ]
    }
}

#[tokio::test]
async fn it_keeps_the_rules_of_a_tool_runner() {
    conformance::runner(&FakeBench(made_up())).await;
}

#[test]
fn it_registers_what_its_manifest_says() {
    let fake = ToolsFake::new(made_up());
    assert_eq!(registration_problems(&fake), Vec::<String>::new());
    assert!(fake.manifest().fake);
}
