// SPDX-License-Identifier: Apache-2.0
//! Every function answers as the old one did, on the cases in `tests/golden/content`.

mod articles;
mod files;
mod hash;
mod long;
mod markdown;
mod mdx;
mod names;

use serde::Deserialize;
use serde_json::{Value, json};

use crate::article::Tool;
use crate::html::escape_html;
use crate::nofollow::NofollowRule;
use crate::tool::{FrameValue, TOOL_GUARD, frame_attributes};
use crate::work::Work;

/// The choice of a team about the links out of its site, as the old functions got it.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RuleInput {
    domain: String,
    nofollow_external_links: bool,
    followed_domains: Vec<String>,
}

impl RuleInput {
    fn rule(&self) -> Option<NofollowRule> {
        NofollowRule::new(
            self.nofollow_external_links,
            &self.domain,
            &self.followed_domains,
        )
    }
}

/// The old functions counted in UTF-16 units, and answered -1 for no place.
fn old_offset(markdown: &str) -> i64 {
    let offset = crate::html::tool_offset(markdown, &Work::new());
    offset.map_or(-1, |offset| {
        let units = markdown[..offset].encode_utf16().count();
        i64::try_from(units).unwrap_or(i64::MAX)
    })
}

/// The page of a mini-tool begins with a guard, which the old one did not have. Without it every other character is the
/// old one, in the page, in the frame and in the attribute of an MDX file.
fn without_guard(text: &str) -> String {
    let as_attribute = escape_html(TOOL_GUARD);
    let as_json = Value::from(TOOL_GUARD).to_string();
    let forms = [TOOL_GUARD, &as_attribute, as_json.trim_matches('"')];
    forms
        .iter()
        .fold(text.to_owned(), |text, form| text.replacen(form, "", 1))
}

fn old_attributes(tool: &Tool) -> Value {
    let attributes = frame_attributes(tool).map(|(name, value)| match value {
        FrameValue::Text(text) => json!([name, without_guard(&text)]),
        FrameValue::Number(number) => json!([name, number]),
    });
    json!(attributes)
}
