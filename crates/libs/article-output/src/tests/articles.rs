// SPDX-License-Identifier: Apache-2.0
//! The HTML of articles, videos, mini-tools and the marks on links.

use ever_pinler_golden_cases::{Cases, GoldenError, cases, check};
use serde::Deserialize;
use serde_json::{Value, json};
use url::Url;

use super::{RuleInput, old_attributes, old_offset, without_guard};
use crate::article::Tool;
use crate::html::{HtmlOptions, article_html, escape_html};
use crate::nofollow::NofollowRule;
use crate::tool::{TOOL_GUARD, TOOL_POLICY, tool_frame, tool_page};
use crate::video::{Videos, youtube_video_id, youtube_watch_address};

/// The four forms of the HTML of an article.
fn four_forms((markdown, tool, rule): (String, Tool, RuleInput)) -> Value {
    let rule = rule.rule();
    let html = |videos| {
        let options = HtmlOptions {
            videos,
            ..HtmlOptions::default()
        };
        article_html(&markdown, &options).unwrap()
    };
    let with_tool = |videos| {
        let options = HtmlOptions {
            videos,
            tool: Some(&tool),
            nofollow: rule.as_ref(),
        };
        without_guard(&article_html(&markdown, &options).unwrap())
    };
    json!({
        "player": html(Videos::Player),
        "address": html(Videos::Address),
        "playerTool": with_tool(Videos::Player),
        "addressTool": with_tool(Videos::Address),
    })
}

fn check_html(file: Cases<'_>) -> Result<(), GoldenError> {
    check(file, four_forms)
}

#[test]
fn articles_give_the_html_they_always_gave() -> Result<(), GoldenError> {
    check_html(cases!("content/html-articles"))
}

#[test]
fn the_examples_of_markdown_give_the_html_they_always_gave() -> Result<(), GoldenError> {
    check_html(cases!("content/html-markdown-spec"))
}

#[test]
fn the_examples_of_github_give_the_html_they_always_gave() -> Result<(), GoldenError> {
    check_html(cases!("content/html-github-spec"))
}

#[test]
fn a_video_is_known_by_its_address() -> Result<(), GoldenError> {
    check(cases!("content/video-ids"), |(address,): (String,)| {
        let id = youtube_video_id(&address)?;
        Some(json!({ "watch": youtube_watch_address(&id), "id": id }))
    })
}

#[test]
fn a_tool_runs_in_the_same_page_and_frame() -> Result<(), GoldenError> {
    check(cases!("content/tool-frame"), |(tool,): (Tool,)| {
        json!({
            "document": without_guard(&tool_page(&tool.html)),
            "attributes": old_attributes(&tool),
            "frame": without_guard(&tool_frame(&tool)),
        })
    })
}

#[test]
fn a_tool_follows_the_opening_paragraph() -> Result<(), GoldenError> {
    check(cases!("content/tool-offset"), |(markdown,): (String,)| {
        old_offset(&markdown)
    })
}

#[test]
fn text_is_escaped() -> Result<(), GoldenError> {
    check(cases!("content/escape-html"), |(text,): (String,)| {
        escape_html(&text)
    })
}

#[test]
fn a_team_chooses_which_links_are_followed() -> Result<(), GoldenError> {
    check(
        cases!("content/nofollow-rule"),
        |(rule, address): (RuleInput, Url)| rule.rule().map(|rule| rule.marks(&address)),
    )
}

/// The options of the old function. It got its rule as a function, and the case holds what that was asked and answered.
#[derive(Deserialize, Default)]
struct OldOptions {
    #[serde(default)]
    videos: Option<String>,
    #[serde(default)]
    tool: Option<Tool>,
    #[serde(default)]
    nofollow: Option<Answers>,
}

#[derive(Deserialize)]
struct Answers {
    calls: Vec<((String,), bool)>,
}

impl Answers {
    /// The rule that follows the hosts the old one followed.
    fn rule(&self) -> Option<NofollowRule> {
        let followed = self.calls.iter().filter(|(_, marked)| !marked);
        let hosts: Vec<String> = followed
            .filter_map(|((address,), _)| host(address))
            .collect();
        NofollowRule::new(true, "example.test", &hosts)
    }
}

fn host(address: &str) -> Option<String> {
    Url::parse(address).ok()?.host_str().map(str::to_owned)
}

fn old_article_html((markdown, options): (String, OldOptions)) -> String {
    let address = options.videos.as_deref() == Some("address");
    let rule = options.nofollow.as_ref().and_then(Answers::rule);
    let options = HtmlOptions {
        videos: if address {
            Videos::Address
        } else {
            Videos::Player
        },
        tool: options.tool.as_ref(),
        nofollow: rule.as_ref(),
    };
    without_guard(&article_html(&markdown, &options).unwrap())
}

fn read<T: for<'de> Deserialize<'de>>(value: &Value) -> Option<T> {
    T::deserialize(value).ok()
}

fn old_answer(function: &str, arguments: &[Value]) -> Option<Value> {
    let first = arguments.first()?;
    Some(match function {
        "articleHtml" => {
            let options = arguments.get(1).map_or(Some(OldOptions::default()), read)?;
            json!(old_article_html((read(first)?, options)))
        }
        "youtubeVideoId" => json!(youtube_video_id(first.as_str()?)),
        "escapeHtml" => json!(escape_html(first.as_str()?)),
        "toolDocument" => json!(without_guard(&tool_page(first.as_str()?))),
        "toolOffset" => json!(old_offset(first.as_str()?)),
        "toolFrame" => json!(without_guard(&tool_frame(&read(first)?))),
        "toolFrameAttributes" => old_attributes(&read(first)?),
        _ => return None,
    })
}

#[test]
fn the_old_tests_get_the_same_answers() -> Result<(), GoldenError> {
    check(
        cases!("content/old-article-html"),
        |(function, arguments): (String, Vec<Value>)| {
            old_answer(&function, &arguments).unwrap_or_else(|| json!("not a case this test knows"))
        },
    )
}

/// A site that drops the `sandbox` of the frame would run the tool with its own rights, so the page stops itself there.
#[test]
fn nothing_of_a_tool_stands_before_the_policy_and_the_guard() {
    let page = tool_page("<p>4</p><script>count()</script>");
    let (head, tool) = page.split_once("<body>").unwrap();
    let policy = head.find(TOOL_POLICY).unwrap();
    let guard = head.find(TOOL_GUARD).unwrap();
    assert!(policy < guard, "{head}");
    assert_eq!(head.matches("<script>").count(), 1, "{head}");
    assert_eq!(tool, "<p>4</p><script>count()</script></body></html>");
}

/// The page stands in an attribute, and in an MDX file in a text of JavaScript. The guard may hold nothing that ends one.
#[test]
fn the_guard_is_one_line_of_plain_signs() {
    let is_plain = |sign: char| sign == ' ' || sign.is_ascii_graphic();
    assert!(TOOL_GUARD.chars().all(is_plain), "{TOOL_GUARD}");
    let inside = TOOL_GUARD.trim_start_matches("<script>");
    assert_eq!(inside.find("</script>"), Some(inside.len() - 9));
}
