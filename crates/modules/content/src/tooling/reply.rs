// SPDX-License-Identifier: Apache-2.0
//! The mini-tool in the answer of a model (`tests/golden/writing/tool-replies.json`).

use ever_pinler_article_output::Tool;
use ever_pinler_text_rules::characters::trim;
use ever_pinler_text_rules::length::utf16_units;
use serde_json::Value;

use super::{HEIGHTS, LONGEST_HTML, LONGEST_TITLE, USUAL_HEIGHT};
use crate::drafts::first_units;

const NO_TOOL: &str = "The model answered with something other than a mini-tool. Ask again, or describe the tool in other words.";
const EMPTY: &str = "The model returned an empty mini-tool. Ask again.";
const TOO_LONG: &str =
    "The model returned a mini-tool past 100,000 characters. Ask for a smaller tool.";

/// Reads the tool, or says what is wrong with the answer. The height a person asked for wins over the one of the model.
pub(crate) fn tool_of(reply: &str, asked: Option<u32>) -> Result<Tool, &'static str> {
    let read: Value = serde_json::from_str(reply).map_err(|_| NO_TOOL)?;
    let text = |name: &str| trim(read[name].as_str().unwrap_or_default());
    let (title, html) = (text("title"), text("html"));
    if title.is_empty() || html.is_empty() {
        return Err(EMPTY);
    }
    if utf16_units(html) > LONGEST_HTML {
        return Err(TOO_LONG);
    }
    Ok(Tool {
        title: first_units(title, LONGEST_TITLE).to_owned(),
        html: html.to_owned(),
        height: asked.unwrap_or_else(|| height_of(&read["height"])),
    })
}

fn height_of(value: &Value) -> u32 {
    let (least, most) = HEIGHTS;
    let Some(height) = value.as_f64().filter(|height| height.fract() == 0.0) else {
        return USUAL_HEIGHT;
    };
    if height <= f64::from(least) {
        return least;
    }
    if height >= f64::from(most) {
        return most;
    }
    // A whole number between the two, so its digits read back.
    format!("{height:.0}").parse().unwrap_or(USUAL_HEIGHT)
}
