// SPDX-License-Identifier: Apache-2.0
//! The operations of this module against the old API: the same addresses, callers, rules for caches and tools.

use std::path::Path;

use ever_pinler_http::Operations;
use ever_pinler_mod_public_tools::PublicToolsModule;
use ever_pinler_module_api::{Module as _, module_problems, tools_of};
use ever_pinler_plugin_api::Version;
use ever_pinler_plugin_api::tool::ToolPolicy;
use ever_pinler_test_utils::{differences_to_old, old_operations};
use serde_json::Value;

/// The operations of the old API this module brings back.
const BROUGHT_BACK: [&str; 12] = [
    "listPublicTools",
    "getCrawlerIdentity",
    "buildStructuredData",
    "analyzeReadability",
    "extractPageOutline",
    "extractSitemapUrls",
    "checkCanonical",
    "checkBrokenLinks",
    "checkRobotsTxt",
    "suggestTitles",
    "suggestMetaDescriptions",
    "checkKeywordDifficulty",
];

#[test]
fn every_operation_is_declared_as_before() {
    let (_, document, problems) = PublicToolsModule::default().router().into_parts();
    assert_eq!(problems, Vec::<String>::new());
    let mut old = old_operations("028");
    old.retain(|one| BROUGHT_BACK.contains(&one.id.as_str()));
    assert_eq!(old.len(), BROUGHT_BACK.len());
    let written = serde_json::to_value(&document).expect("a document");
    assert_eq!(differences_to_old(&written, &old), Vec::<String>::new());

    let declared = Operations::of(&document, None);
    assert_eq!(declared.iter().count(), old.len());
    let mut tools: Vec<_> = declared
        .iter()
        .filter_map(|one| match &one.policy.tool {
            ToolPolicy::Tool(note) => Some(note.name.to_string()),
            ToolPolicy::Exempt { .. } => None,
        })
        .collect();
    tools.sort();
    let names = [
        "analyze_readability",
        "build_structured_data",
        "check_broken_links",
        "check_canonical",
        "check_keyword_difficulty",
        "check_robots_txt",
        "extract_page_outline",
        "extract_sitemap_urls",
        "get_crawler_identity",
        "list_public_tools",
        "suggest_meta_descriptions",
        "suggest_titles",
    ];
    assert_eq!(tools, names);
}

/// Every description in a schema, wherever it stands.
fn descriptions(schema: &Value) -> Vec<&str> {
    let members = schema.as_object().into_iter().flatten();
    let own = schema["description"].as_str();
    let inside = members.flat_map(|(_, member)| descriptions(member));
    let items = schema.as_array().into_iter().flatten();
    own.into_iter()
        .chain(inside)
        .chain(items.flat_map(descriptions))
        .collect()
}

#[test]
fn every_tool_tells_an_agent_what_the_old_one_told() {
    let (tools, problems) = tools_of(&PublicToolsModule::default());
    assert_eq!(problems, Vec::<String>::new());
    assert_eq!(tools.len(), BROUGHT_BACK.len());
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../contracts/tools/schemas");
    for tool in &tools {
        let name = tool.note.name.as_str();
        let record = std::fs::read_to_string(folder.join(format!("{name}.json"))).expect(name);
        let record: Value = serde_json::from_str(&record).expect(name);
        let description = Some(tool.description.as_str());
        assert_eq!(description, record["description"].as_str(), "{name}");
        let words = descriptions(&tool.input);
        for old in descriptions(&record["inputSchema"]) {
            assert!(words.contains(&old), "{name} no longer says {old:?}");
        }
    }
}

/// What the server asks of a module before it starts.
#[test]
fn the_module_fits_together() {
    let found = module_problems(&PublicToolsModule::default(), &Version::new(0, 1, 0));
    assert_eq!(found, Vec::<String>::new());
}
