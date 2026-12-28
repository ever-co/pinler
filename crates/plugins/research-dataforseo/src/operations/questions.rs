// SPDX-License-Identifier: Apache-2.0
//! The question behind each kind of research, in the form of the supplier's public documentation (read on 2026-12-23).

use ever_pinler_core::contract::Answer;
use ever_pinler_research_provider_api::RunRequest;
use ever_pinler_supplier_evidence::TIMEOUT_MS;
use serde_json::{Value, json};
use time::Date;

use super::form::Form;
use super::offers::{ENGINE, ENGINES, MODEL, PERPLEXITY, PROMPT};
use super::{Operation, market};
use crate::wire::{NO_ROWS, Question, Row, SOME_PAGES, members};

/// A model that searches the web works for up to 120 seconds (the supplier's page of its live answers, read on
/// 2026-12-24). Whoever hangs up before pays for an answer that is lost.
const MODEL_ANSWERS_MS: u64 = 125_000;

const LONGEST_PROMPT: usize = 4_000;
const LONGEST_MODEL: usize = 150;
/// How many results of a search are asked for.
const SEARCH_DEPTH: u32 = 20;
/// How many rows are asked for. The supplier charges for each one it sends.
const MOST_ROWS: u32 = 50;
const MOST_COMPETITORS: u32 = 30;

/// The question of a run on the day `today`, or a sentence for every field that is wrong.
pub(crate) fn question(
    operation: Operation,
    request: &RunRequest,
    today: Date,
) -> Answer<Question> {
    let mut form = Form::new(request);
    let (path, body) = match operation {
        Operation::Market(index) => return market::question(index, request, today),
        Operation::Keywords => keywords(&mut form),
        Operation::Rank => rank(&mut form),
        Operation::Backlinks => backlinks(&mut form),
        Operation::Links => links(&mut form),
        Operation::Domain => domain(&mut form),
        Operation::Competitors => competitors(&mut form),
        Operation::KeywordGap => keyword_gap(&mut form),
        Operation::LinkGap => link_gap(&mut form),
        Operation::Answers => answers(&mut form),
    };
    form.end()?;
    Ok(Question {
        path,
        body,
        timeout_ms: match operation {
            Operation::Answers => MODEL_ANSWERS_MS,
            _ => TIMEOUT_MS,
        },
        also: match operation {
            Operation::Answers => None,
            Operation::Rank => Some(SOME_PAGES),
            _ => Some(NO_ROWS),
        },
    })
}

/// Where a question goes and what it says.
type Asked = (String, Row);

fn asked<const N: usize>(path: &str, question: [(&str, Value); N]) -> Asked {
    (path.to_owned(), members(question))
}

fn in_market(form: &mut Form<'_>, (path, body): Asked) -> Asked {
    (path, form.in_market(body))
}

fn keywords(form: &mut Form<'_>) -> Asked {
    let keyword = form.keyword();
    let question = [("keywords", json!([keyword])), ("limit", json!(MOST_ROWS))];
    let path = "dataforseo_labs/google/keyword_ideas/live";
    in_market(form, asked(path, question))
}

fn rank(form: &mut Form<'_>) -> Asked {
    form.needs_the_project();
    let keyword = form.keyword();
    let question = [("keyword", json!(keyword)), ("depth", json!(SEARCH_DEPTH))];
    let path = "serp/google/organic/live/advanced";
    let (path, mut body) = in_market(form, asked(path, question));
    body.insert("device".to_owned(), json!(form.device()));
    (path, body)
}

fn domain(form: &mut Form<'_>) -> Asked {
    let target = form.target();
    let path = "dataforseo_labs/google/domain_rank_overview/live";
    in_market(form, asked(path, [("target", json!(target))]))
}

fn competitors(form: &mut Form<'_>) -> Asked {
    let target = form.target();
    let question = [
        ("target", json!(target)),
        ("item_types", json!(["organic"])),
        ("limit", json!(MOST_COMPETITORS)),
    ];
    let path = "dataforseo_labs/google/competitors_domain/live";
    in_market(form, asked(path, question))
}

fn keyword_gap(form: &mut Form<'_>) -> Asked {
    let (competitor, project) = form.both_sites();
    let most_searched = "keyword_data.keyword_info.search_volume,desc";
    let question = [
        ("target1", json!(competitor)),
        ("target2", json!(project)),
        ("intersections", json!(false)),
        ("item_types", json!(["organic"])),
        ("order_by", json!([most_searched])),
        ("limit", json!(MOST_ROWS)),
    ];
    let path = "dataforseo_labs/google/domain_intersection/live";
    in_market(form, asked(path, question))
}

fn backlinks(form: &mut Form<'_>) -> Asked {
    let target = ("target", json!(form.target()));
    let [subdomains, status] = live_links();
    asked("backlinks/summary/live", [target, subdomains, status])
}

fn links(form: &mut Form<'_>) -> Asked {
    let target = ("target", json!(form.target()));
    let [subdomains, status] = live_links();
    let every_link = ("mode", json!("as_is"));
    let limit = ("limit", json!(MOST_ROWS));
    let question = [target, subdomains, status, every_link, limit];
    asked("backlinks/backlinks/live", question)
}

fn link_gap(form: &mut Form<'_>) -> Asked {
    let (competitor, project) = form.both_sites();
    let [subdomains, status] = live_links();
    let question = [
        ("targets", json!({ "1": competitor })),
        ("exclude_targets", json!([project])),
        subdomains,
        status,
        ("limit", json!(MOST_ROWS)),
    ];
    asked("backlinks/domain_intersection/live", question)
}

/// Links that are there today, to the site and everything under it.
fn live_links() -> [(&'static str, Value); 2] {
    [
        ("include_subdomains", json!(true)),
        ("backlinks_status_type", json!("live")),
    ]
}

fn answers(form: &mut Form<'_>) -> Asked {
    form.may_name_the_project();
    let prompt = form.check.text("prompt", PROMPT, LONGEST_PROMPT);
    let engine = form.check.choice("engine", ENGINE, &ENGINES);
    let model = form.check.text("model", MODEL, LONGEST_MODEL);
    let question = [("user_prompt", json!(prompt)), ("model_name", json!(model))];
    let path = format!("ai_optimization/{engine}/llm_responses/live");
    let (path, mut body) = asked(&path, question);
    if engine != PERPLEXITY {
        body.insert("web_search".to_owned(), json!(true));
    }
    (path, body)
}
