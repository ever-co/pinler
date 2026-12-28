// SPDX-License-Identifier: Apache-2.0
//! Writes a robots file from a form, and the forms to start from.

use ever_pinler_stable_json::number_text;
use ever_pinler_text_rules::characters::trim;
use ever_pinler_text_rules::loose;
use serde::Serialize;
use serde_json::Value;

/// A form to start from.
#[derive(Debug, Clone, Copy, Serialize)]
pub struct Template {
    /// The name other programs know it by.
    #[serde(skip)]
    pub key: &'static str,
    /// The name a person reads.
    pub label: &'static str,
    /// When to take it.
    pub description: &'static str,
    /// The groups it writes.
    pub groups: &'static [GroupPlan],
    /// The sitemaps it writes.
    pub sitemaps: &'static [&'static str],
}

/// One group of a form.
#[derive(Debug, Clone, Copy, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GroupPlan {
    /// The crawlers.
    pub user_agents: &'static [&'static str],
    /// The paths they may read.
    pub allow: &'static [&'static str],
    /// The paths they may not read.
    pub disallow: &'static [&'static str],
}

const EVERY_CRAWLER: GroupPlan = GroupPlan {
    user_agents: &["*"],
    allow: &[],
    disallow: &[],
};

/// The forms to start from.
pub const TEMPLATES: [Template; 5] = [
    Template {
        key: "allowAll",
        label: "Allow everything",
        description: "Every crawler may read every page.",
        groups: &[EVERY_CRAWLER],
        sitemaps: &[],
    },
    Template {
        key: "blockAll",
        label: "Block everything",
        description: "Asks every crawler to stay out. Use it on staging sites, never on a live site.",
        groups: &[GroupPlan {
            disallow: &["/"],
            ..EVERY_CRAWLER
        }],
        sitemaps: &[],
    },
    Template {
        key: "wordpress",
        label: "WordPress",
        description: "Keeps crawlers out of the admin area but lets them load admin-ajax.php, which themes and plugins need.",
        groups: &[GroupPlan {
            allow: &["/wp-admin/admin-ajax.php"],
            disallow: &["/wp-admin/"],
            ..EVERY_CRAWLER
        }],
        sitemaps: &[],
    },
    Template {
        key: "store",
        label: "Online store",
        description: "Keeps crawlers out of cart, checkout, account and search pages, and out of sorted or filtered copies of product lists.",
        groups: &[GroupPlan {
            disallow: &[
                "/cart",
                "/checkout",
                "/account",
                "/search",
                "/*?*sort_by=",
                "/*?*sort=",
                "/*?*filter",
            ],
            ..EVERY_CRAWLER
        }],
        sitemaps: &[],
    },
    Template {
        key: "blockAiTraining",
        label: "Block AI training",
        description: "Asks GPTBot, CCBot and Google-Extended not to use your pages for AI training. Every other crawler keeps full access.",
        groups: &[
            EVERY_CRAWLER,
            GroupPlan {
                user_agents: &["GPTBot", "CCBot", "Google-Extended"],
                allow: &[],
                disallow: &["/"],
            },
        ],
        sitemaps: &[],
    },
];

/// Writes a robots file from a form: `groups` with their `userAgents`, `allow`, `disallow` and `crawlDelay`, and
/// `sitemaps`. One block per group, a blank line between blocks, sitemaps last. A group without rules gets `Disallow:`,
/// so it stays a group of its own that allows everything. What is no list is left out.
#[must_use]
pub fn generate(form: &Value) -> String {
    let groups = form["groups"].as_array().map(Vec::as_slice);
    let written = groups.unwrap_or_default().iter().filter_map(block);
    let mut blocks: Vec<String> = written.collect();
    let sitemaps = lines("Sitemap", &form["sitemaps"]);
    if !sitemaps.is_empty() {
        blocks.push(sitemaps.join("\n"));
    }
    if blocks.is_empty() {
        return String::new();
    }
    format!("{}\n", blocks.join("\n\n"))
}

fn block(group: &Value) -> Option<String> {
    let mut written = lines("User-agent", &group["userAgents"]);
    if written.is_empty() {
        return None;
    }
    let mut rules = lines("Disallow", &group["disallow"]);
    rules.extend(lines("Allow", &group["allow"]));
    if rules.is_empty() {
        rules.push("Disallow:".to_owned());
    }
    written.extend(rules);
    written.extend(crawl_delay(&group["crawlDelay"]));
    Some(written.join("\n"))
}

fn lines(field: &str, values: &Value) -> Vec<String> {
    let values = values.as_array().map_or_default(Vec::as_slice);
    let texts = values.iter().map(|value| on_one_line(&loose::text(value)));
    let filled = texts.filter(|text| !text.is_empty());
    filled.map(|text| format!("{field}: {text}")).collect()
}

/// Line breaks become spaces, so a value can never start a line of its own.
fn on_one_line(text: &str) -> String {
    let parts: Vec<&str> = trim(text)
        .split(['\r', '\n'])
        .filter(|part| !part.is_empty())
        .collect();
    parts.join(" ")
}

fn crawl_delay(value: &Value) -> Option<String> {
    let text = loose::text(value);
    if trim(&text).is_empty() {
        return None;
    }
    let seconds = match value {
        Value::Bool(is_true) => f64::from(u8::from(*is_true)),
        _ => loose::number(&text)?,
    };
    let is_usable = seconds.is_finite() && seconds >= 0.0;
    is_usable.then(|| format!("Crawl-delay: {}", number_text(seconds)))
}
