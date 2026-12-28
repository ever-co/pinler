// SPDX-License-Identifier: Apache-2.0
//! The file of an article in the repository of a site: front matter in YAML and the text, as Markdown or MDX.

mod body;
mod mdx;
mod names;
#[cfg(test)]
mod tests;

use std::fmt::Write;

use ever_pinler_text_rules::characters::trim;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha1::{Digest, Sha1};

use self::body::Body;
use crate::article::{Article, Tool};
use crate::hash::hexadecimal;
use crate::html::tool_offset;
use crate::tool::{FrameValue, frame_attributes, tool_frame};
use crate::work::{TooLongError, Work};

pub use mdx::mdx_safe;
pub use names::{
    FileRuleError, article_path, checked_branch, checked_folder, checked_repository, sync_branch,
};

/// The kind of file a site reads.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum FileExtension {
    /// Markdown, `.md`.
    #[default]
    Md,
    /// Markdown with components, `.mdx`.
    Mdx,
}

impl FileExtension {
    /// The ending of the file, without its dot.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Md => "md",
            Self::Mdx => "mdx",
        }
    }
}

/// What the front matter says besides the article itself. An empty text counts as none.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FileDetails<'a> {
    /// The language of the article, for example `en`.
    pub language: &'a str,
    /// When it was first published.
    pub date: &'a str,
    /// When it was published again.
    pub updated: Option<&'a str>,
    /// Its address on the site.
    pub url: Option<&'a str>,
}

/// The whole file of an article.
///
/// # Errors
///
/// [`TooLongError`] when a paragraph, a table or the whole text holds so much that the server would work on it for long.
pub fn article_file(
    article: &Article<'_>,
    details: &FileDetails<'_>,
    extension: FileExtension,
) -> Result<String, TooLongError> {
    let work = Work::new();
    let body = trim(article.markdown);
    let body = match article.tool {
        Some(tool) => body_with_tool(body, tool, extension, &work),
        None => Body::new(body),
    };
    let body = match extension {
        FileExtension::Md => body.into_text(),
        FileExtension::Mdx => mdx::safe_body(body, &work),
    };
    let file = format!("{}\n\n{body}\n", front_matter(article, details));
    work.checked(file, article.markdown)
}

fn front_matter(article: &Article<'_>, details: &FileDetails<'_>) -> String {
    let given = |value: Option<&str>| value.filter(|text| !text.is_empty()).map(yaml_string);
    let mut members = vec![
        ("title", yaml_string(article.title)),
        ("description", yaml_string(article.meta_description)),
        ("slug", yaml_string(article.slug)),
        ("date", yaml_string(details.date)),
    ];
    members.extend(given(details.updated).map(|updated| ("updated", updated)));
    members.push(("lang", yaml_string(details.language)));
    members.extend(given(details.url).map(|url| ("canonical_url", url)));
    if let Some(cover) = article.cover {
        members.push(("cover", yaml_string(&cover.url)));
        members.push(("cover_alt", yaml_string(&cover.alt)));
        members.push(("cover_credit", yaml_string(&cover.credit)));
    }
    if let Some(tool) = article.tool {
        members.push(("tool_title", yaml_string(&tool.title)));
        members.push(("tool_height", tool.height.to_string()));
    }
    let mut matter = "---\n".to_owned();
    for (name, value) in members {
        matter.extend([name, ": ", &value, "\n"]);
    }
    matter.push_str("---");
    matter
}

/// A text of JSON is one of YAML too, once the characters are escaped that JSON leaves as they are and YAML refuses or
/// reads as line ends.
fn yaml_string(text: &str) -> String {
    let mut written = String::with_capacity(text.len() + 2);
    for character in json_string(text).chars() {
        let unsafe_in_yaml = matches!(
            character,
            '\u{7f}'..='\u{9f}' | '\u{2028}' | '\u{2029}' | '\u{fffe}' | '\u{ffff}'
        );
        if unsafe_in_yaml {
            let _ = write!(written, "\\u{:04x}", u32::from(character));
        } else {
            written.push(character);
        }
    }
    written
}

fn json_string(text: &str) -> String {
    Value::from(text).to_string()
}

/// The mini-tool is a block of its own where the HTML of the article shows it: after the opening paragraph, or first.
fn body_with_tool(body: &str, tool: &Tool, extension: FileExtension, work: &Work) -> Body {
    let (before, after) = match tool_offset(body, work) {
        Some(offset) => {
            let (before, after) = body.split_at(offset);
            (before, without_empty_lines(after))
        }
        None => ("", body),
    };
    let block = match extension {
        FileExtension::Md => markdown_block(tool),
        FileExtension::Mdx => mdx_block(tool),
    };
    Body::with_tool(before, &block, after)
}

/// The text without the empty lines it starts with.
fn without_empty_lines(text: &str) -> &str {
    let content = text.trim_start_matches([' ', '\t', '\r', '\n']);
    let blank = &text[..text.len() - content.len()];
    let line_start = blank.rfind(['\r', '\n']).map_or(0, |at| at + 1);
    &text[line_start..]
}

/// A block of HTML in Markdown ends at the first empty line, so the frame stays on one line: the line ends in its
/// values are written as references, which read back as the same characters.
fn markdown_block(tool: &Tool) -> String {
    let frame = tool_frame(tool);
    let frame = frame.trim_end_matches('\n');
    frame.replace('\r', "&#13;").replace('\n', "&#10;")
}

/// MDX reads the frame as a component: two attributes have other names there, and a value that is no plain word goes in
/// as a text of JavaScript, which keeps quotes, braces and `<` as text.
fn mdx_block(tool: &Tool) -> String {
    let attributes = frame_attributes(tool).map(|(name, value)| {
        let name = match name {
            "srcdoc" => "srcDoc",
            "referrerpolicy" => "referrerPolicy",
            other => other,
        };
        match value {
            FrameValue::Number(number) => format!("{name}={{{number}}}"),
            FrameValue::Text(text) if is_plain(&text) => format!("{name}=\"{text}\""),
            FrameValue::Text(text) => format!("{name}={{{}}}", json_string(&text)),
        }
    });
    format!(
        "<figure className=\"pinler-tool\"><iframe {} /></figure>",
        attributes.join(" ")
    )
}

fn is_plain(value: &str) -> bool {
    let allowed = |byte: u8| byte.is_ascii_alphanumeric() || matches!(byte, b'%' | b'-');
    !value.is_empty() && value.bytes().all(allowed)
}

/// The date a file written earlier gave the article, so that publishing it again keeps its place in the list of the
/// site.
#[must_use]
pub fn written_date(file: &str) -> Option<String> {
    let (block, _) = file.strip_prefix("---\n")?.split_once("\n---")?;
    let mut lines = block.split(['\n', '\r', '\u{2028}', '\u{2029}']);
    let date = lines.find_map(|line| {
        let value = line.strip_prefix("date: ")?;
        let quoted = value.len() > 1 && value.starts_with('"') && value.ends_with('"');
        quoted.then_some(value)
    })?;
    serde_json::from_str(date).ok()
}

/// The id Git gives a file with this content, so that Pinler can tell its own files from those someone changed.
#[must_use]
pub fn git_blob_id(content: &str) -> String {
    let mut hash = Sha1::new();
    hash.update(format!("blob {}\0", content.len()));
    hash.update(content);
    hexadecimal(&hash.finalize())
}
