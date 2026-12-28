// SPDX-License-Identifier: Apache-2.0
//! The way through the nodes of the blocks, with its limits.

use ever_pinler_page_reader::html::{ElementRef, Tree};
use ever_pinler_page_rule_api::Finding;
use ever_pinler_research_provider_api::{Observation, Observed};
use serde_json::{Map, Value, json};

use crate::blocks::{self, Block};
use crate::fields::{Field, PREVIEW, Place, State};

const BLOCKS: usize = 16;
const NODES: usize = 64;
const DEEPEST: usize = 8;
/// The types of an article, the first one that fits names it.
const ARTICLES: [&str; 3] = ["Article", "NewsArticle", "BlogPosting"];
const KNOWN_WORDS: [&str; 4] = ["@context", "@type", "@graph", "@id"];

const MANY_BLOCKS: &str = "The script limit left additional JSON-LD blocks uninspected.";
const EXTERNAL: &str = "An external script was not inspected.";
const NO_JSON: &str = "A block could not be parsed as JSON.";
const TOO_LARGE: &str = "A block with more than 10,000 values was not inspected.";
const TOO_MUCH: &str = "The node or depth limit left more markup uninspected.";
const NO_OBJECT: &str = "A node was not an inline JSON object.";
const NO_CONTEXT: &str = "A missing or unsupported context left a node uninterpreted.";
const EXPANDED: &str = "Expanded properties or additional JSON-LD keywords were not interpreted.";
const NO_TYPE: &str = "A graph entry without a declared type was not interpreted.";
const NOT_RELATED: &str = "A related entity was a reference or lacked the supported inline type.";
const OTHER_FORM: &str = "Text in another representation was not interpreted.";
const ELSEWHERE: &str = "An identified node may have fields in another description.";

/// What a node is expected to be, by the member it stands in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Role {
    Root,
    Question,
    Answer,
}

/// How a node was reached.
#[derive(Clone, Copy)]
struct Way<'a> {
    /// Whether a node above it speaks the language of schema.org.
    is_schema: bool,
    role: Role,
    depth: usize,
    /// The name of the node it belongs to.
    parent: Option<&'a str>,
}

#[derive(Default)]
struct Walk {
    fields: Vec<Finding>,
    /// Why something was not read, each reason once with the first place it held.
    limitations: Vec<(&'static str, Place)>,
    parsed: usize,
    visited: usize,
    articles: usize,
    faq_pages: usize,
    questions: usize,
    answers: usize,
}

/// What the blocks of a page say: how far they were read, then every field in the order it was looked at. The blocks are
/// read one after the other, and none past the limit.
pub(crate) fn of(tree: &Tree) -> Vec<Finding> {
    let mut scripts = blocks::scripts(tree);
    let first: Vec<ElementRef<'_>> = scripts.by_ref().take(BLOCKS).collect();
    let count = first.len() + scripts.count();
    let mut walk = Walk::default();
    let start = |block: usize| Place {
        block,
        pointer: String::new(),
    };
    if count > BLOCKS {
        walk.limit(MANY_BLOCKS, &start(BLOCKS + 1));
    }
    for (number, script) in (1..).zip(first) {
        let at = start(number);
        match blocks::read(script) {
            Block::Elsewhere => walk.limit(EXTERNAL, &at),
            Block::Broken => walk.limit(NO_JSON, &at),
            Block::TooLarge => walk.limit(TOO_LARGE, &at),
            Block::TooDeep => {
                walk.parsed += 1;
                walk.limit(TOO_MUCH, &at);
            }
            Block::Data(data) => {
                walk.parsed += 1;
                let way = Way {
                    is_schema: false,
                    role: Role::Root,
                    depth: 0,
                    parent: None,
                };
                walk.visit(&data, &at, way);
            }
        }
    }
    let mut findings = vec![walk.coverage(count)];
    findings.append(&mut walk.fields);
    findings
}

impl Walk {
    fn limit(&mut self, reason: &'static str, at: &Place) {
        if !self.limitations.iter().any(|(known, _)| *known == reason) {
            self.limitations.push((reason, at.clone()));
        }
    }

    fn visit(&mut self, value: &Value, at: &Place, way: Way<'_>) {
        if way.depth > DEEPEST || self.visited >= NODES {
            self.limit(TOO_MUCH, at);
            return;
        }
        self.visited += 1;
        match value {
            Value::Array(items) => self.visit_items(items, at, way),
            Value::Object(node) => self.visit_node(node, at, way),
            _ => self.limit(NO_OBJECT, at),
        }
    }

    fn visit_items(&mut self, items: &[Value], at: &Place, way: Way<'_>) {
        for (index, item) in items.iter().enumerate() {
            let below = Way {
                depth: way.depth + 1,
                ..way
            };
            self.visit(item, &at.step(index), below);
            if self.visited >= NODES || way.depth >= DEEPEST {
                if index + 1 < items.len() {
                    self.limit(TOO_MUCH, &at.step(index + 1));
                }
                return;
            }
        }
    }

    fn visit_node(&mut self, node: &Map<String, Value>, at: &Place, way: Way<'_>) {
        let text = |name: &str| node.get(name).and_then(Value::as_str);
        let way = Way {
            is_schema: node.get("@context").map_or(way.is_schema, is_schema_org),
            ..way
        };
        let below = Way {
            depth: way.depth + 1,
            parent: text("@id").or_else(|| text("name")).or(way.parent),
            ..way
        };
        // Graph entries may supply their own context even if the container has none.
        if let Some(graph) = node.get("@graph") {
            let root = Way {
                role: Role::Root,
                ..below
            };
            self.visit(graph, &at.step("@graph"), root);
        }
        if !way.is_schema {
            let says_more = node.contains_key("@context") || node.contains_key("@type");
            if says_more || !node.contains_key("@graph") {
                self.limit(NO_CONTEXT, at);
            }
            return;
        }
        let is_expanded = |name: &String| {
            name.contains(':') || (name.starts_with('@') && !KNOWN_WORDS.contains(&name.as_str()))
        };
        if node.keys().any(is_expanded) {
            self.limit(EXPANDED, at);
            return;
        }
        let kinds = kinds_of(node);
        match way.role {
            Role::Root => self.read_root(node, at, &kinds, below),
            Role::Question if kinds.contains(&"Question") => {
                self.questions += 1;
                self.field(node, at, "Question", "name", None);
                self.related(
                    node,
                    at,
                    ("Question", "acceptedAnswer"),
                    Role::Answer,
                    below,
                );
            }
            Role::Answer if kinds.contains(&"Answer") => {
                self.answers += 1;
                self.field(node, at, "Answer", "text", way.parent);
            }
            Role::Question | Role::Answer => self.limit(NOT_RELATED, at),
        }
    }

    fn read_root(&mut self, node: &Map<String, Value>, at: &Place, kinds: &[&str], below: Way<'_>) {
        if kinds.is_empty() && !node.contains_key("@graph") {
            self.limit(NO_TYPE, at);
            return;
        }
        if let Some(article) = ARTICLES.iter().find(|kind| kinds.contains(kind)) {
            self.articles += 1;
            self.field(node, at, article, "headline", None);
            self.field(node, at, article, "datePublished", None);
        }
        if kinds.contains(&"FAQPage") {
            self.faq_pages += 1;
            self.related(node, at, ("FAQPage", "mainEntity"), Role::Question, below);
        }
    }

    /// A field that holds a text.
    fn field(
        &mut self,
        node: &Map<String, Value>,
        at: &Place,
        kind: &str,
        name: &str,
        parent: Option<&str>,
    ) {
        let state = State::of(node.get(name), true);
        self.told(&Field {
            node,
            at,
            kind,
            name,
            state,
            parent,
        });
    }

    /// A field that holds other nodes, which are looked at next.
    fn related(
        &mut self,
        node: &Map<String, Value>,
        at: &Place,
        (kind, name): (&str, &str),
        role: Role,
        below: Way<'_>,
    ) {
        let value = node.get(name);
        let state = State::of(value, false);
        let is_missing = state.is_missing();
        self.told(&Field {
            node,
            at,
            kind,
            name,
            state,
            parent: None,
        });
        if let Some(value) = value.filter(|_| !is_missing) {
            self.visit(value, &at.step(name), Way { role, ..below });
        }
    }

    fn told(&mut self, field: &Field<'_>) {
        if field.state == State::NotRead {
            self.limit(OTHER_FORM, &field.place());
        }
        if field.state.is_missing() && field.is_identified() {
            self.limit(ELSEWHERE, field.at);
        }
        self.fields.push(field.finding());
    }

    fn coverage(&self, blocks: usize) -> Finding {
        let value = match (blocks, self.limitations.is_empty()) {
            (0, _) => "no JSON-LD blocks",
            (_, true) => "inspected",
            (_, false) => "partial",
        };
        let limitations = self.limitations.iter().map(
            |(reason, at)| json!({ "reason": reason, "block": at.block, "pointer": at.pointer }),
        );
        let details = [
            ("scripts", json!(blocks)),
            ("parsed", json!(self.parsed)),
            ("visited", json!(self.visited)),
            (
                "entities",
                json!({
                    "articles": self.articles,
                    "faqPages": self.faq_pages,
                    "questions": self.questions,
                    "answers": self.answers,
                }),
            ),
            (
                "limits",
                json!({ "scripts": BLOCKS, "nodes": NODES, "depth": DEEPEST, "preview": PREVIEW }),
            ),
            ("limitations", limitations.collect()),
        ];
        Finding {
            observation: Observation {
                kind: "structured-page-coverage".to_owned(),
                label: "Embedded Article and FAQ inspection".to_owned(),
                value: Some(Observed::Text(value.to_owned())),
                url: None,
                details: Some(
                    details
                        .map(|(name, value)| (name.to_owned(), value))
                        .into_iter()
                        .collect(),
                ),
            },
            action: None,
        }
    }
}

/// Whether a context is the one of schema.org and nothing else.
fn is_schema_org(context: &Value) -> bool {
    match context {
        Value::String(address) => {
            after_schema_org(address).is_some_and(|rest| rest.is_empty() || rest == "/")
        }
        Value::Object(words) if words.len() == 1 => {
            let address = words.get("@vocab").and_then(Value::as_str);
            address.and_then(after_schema_org) == Some("/")
        }
        _ => false,
    }
}

fn after_schema_org(address: &str) -> Option<&str> {
    let host = address.strip_prefix("http")?;
    let host = host.strip_prefix('s').unwrap_or(host);
    host.strip_prefix("://schema.org")
}

/// The types a node names, without the address of schema.org.
fn kinds_of(node: &Map<String, Value>) -> Vec<&str> {
    let named = match node.get("@type") {
        Some(Value::Array(kinds)) => kinds.as_slice(),
        Some(kind) => std::slice::from_ref(kind),
        None => &[],
    };
    let texts = named.iter().filter_map(Value::as_str);
    let kinds = texts.map(|kind| {
        let short = after_schema_org(kind).and_then(|rest| rest.strip_prefix('/'));
        short.unwrap_or(kind)
    });
    kinds.collect()
}
