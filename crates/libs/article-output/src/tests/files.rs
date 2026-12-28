// SPDX-License-Identifier: Apache-2.0
//! The files of articles, their dates and ids.

use ever_pinler_golden_cases::{Cases, GoldenError, cases, check};
use ever_pinler_text_rules::characters::trim;
use serde::Deserialize;
use serde_json::{Value, json};

use super::{old_offset, without_guard};
use crate::article::{Article, Cover, Tool};
use crate::file::{FileDetails, FileExtension, article_file, git_blob_id, mdx_safe, written_date};

/// The cases of `mdx-safe`, counted from 0, in which a mark has its backslash already. The old code wrote a second one,
/// which takes the meaning of the first away, so MDX read the mark as code. See `tests/golden/content/README.md`.
const ESCAPED_BEFORE: [usize; 9] = [127, 156, 166, 198, 249, 252, 272, 277, 287];
/// The examples of Markdown for which the MDX files change for the same reason.
const FILES_ESCAPED_BEFORE: [&str; 2] = ["spec_test_12", "spec_test_14"];
/// The one of GitHub in which an address took the backslash in.
const FILE_BEHIND_ADDRESS: &str = "autolink cut at less-than";

/// The fields the old function got.
#[derive(Deserialize)]
pub(super) struct FileFields {
    title: String,
    description: String,
    slug: String,
    language: String,
    date: String,
    updated: Option<String>,
    url: Option<String>,
    cover: Option<Cover>,
    markdown: String,
    tool: Option<Tool>,
}

impl FileFields {
    pub(super) fn file(&self, with_tool: bool, extension: FileExtension) -> String {
        let article = Article {
            title: &self.title,
            slug: &self.slug,
            meta_description: &self.description,
            markdown: &self.markdown,
            sources: &[],
            cover: self.cover.as_ref(),
            tool: self.tool.as_ref().filter(|_| with_tool),
        };
        let details = FileDetails {
            language: &self.language,
            date: &self.date,
            updated: self.updated.as_deref(),
            url: self.url.as_deref(),
        };
        let file = article_file(&article, &details, extension).unwrap();
        if with_tool {
            without_guard(&file)
        } else {
            file
        }
    }
}

fn four_files((fields,): (FileFields,)) -> Value {
    let md = fields.file(false, FileExtension::Md);
    let mdx = fields.file(false, FileExtension::Mdx);
    let tool_md = fields.file(true, FileExtension::Md);
    let tool_mdx = fields.file(true, FileExtension::Mdx);
    let ids = json!({
        "md": git_blob_id(&md),
        "mdx": git_blob_id(&mdx),
        "mdTool": git_blob_id(&tool_md),
        "mdxTool": git_blob_id(&tool_mdx),
    });
    json!({
        "md": md,
        "mdx": mdx,
        "mdTool": tool_md,
        "mdxTool": tool_mdx,
        "ids": ids,
        "toolOffset": old_offset(trim(&fields.markdown)),
    })
}

fn check_files(file: Cases<'_>) -> Result<(), GoldenError> {
    check(file, four_files)
}

/// The cases with some old answers put right, by the number and the name of a case. Each one named has to need it.
fn put_right(cases: &Cases<'_>, right: impl Fn(usize, &str, &Value) -> Option<Value>) -> String {
    let mut file: Value = serde_json::from_str(cases.text).unwrap_or_default();
    let all = file["cases"].as_array_mut();
    for (number, case) in all.into_iter().flatten().enumerate() {
        let name = case["name"].as_str().unwrap_or_default();
        if let Some(answer) = right(number, name, &case["output"]) {
            assert_ne!(answer, case["output"], "case {number} {name}");
            case["output"] = answer;
        }
    }
    file.to_string()
}

fn without_second_backslash(text: &str) -> String {
    let marks = ["{", "}", "<"].into_iter();
    marks.fold(text.to_owned(), |text, mark| {
        text.replace(&format!("\\\\{mark}"), &format!("\\{mark}"))
    })
}

/// The four files of an article with the MDX ones put right.
fn with_mdx_right(files: &Value, right: impl Fn(&str) -> String) -> Value {
    let mut files = files.clone();
    for kind in ["mdx", "mdxTool"] {
        let file = right(files[kind].as_str().unwrap_or_default());
        files["ids"][kind] = json!(git_blob_id(&file));
        files[kind] = json!(file);
    }
    files
}

#[test]
fn articles_give_the_files_they_always_gave() -> Result<(), GoldenError> {
    check_files(cases!("content/file-articles"))
}

#[test]
fn the_examples_of_markdown_give_the_files_they_always_gave() -> Result<(), GoldenError> {
    let cases = cases!("content/file-markdown-spec");
    let text = put_right(&cases, |_, name, files| {
        let is_named = FILES_ESCAPED_BEFORE.contains(&name);
        is_named.then(|| with_mdx_right(files, without_second_backslash))
    });
    check_files(Cases {
        text: &text,
        ..cases
    })
}

#[test]
fn the_examples_of_github_give_the_files_they_always_gave() -> Result<(), GoldenError> {
    let cases = cases!("content/file-github-spec");
    let text = put_right(&cases, |_, name, files| {
        let is_named = name == FILE_BEHIND_ADDRESS;
        is_named.then(|| with_mdx_right(files, |file| file.replace("\\<", " \\<")))
    });
    check_files(Cases {
        text: &text,
        ..cases
    })
}

#[test]
fn mdx_reads_the_text_as_text() -> Result<(), GoldenError> {
    let cases = cases!("content/mdx-safe");
    let text = put_right(&cases, |number, _, written| {
        let is_named = ESCAPED_BEFORE.contains(&number);
        let written = written.as_str().unwrap_or_default();
        is_named.then(|| json!(without_second_backslash(written)))
    });
    let cases = Cases {
        text: &text,
        ..cases
    };
    check(cases, |(markdown,): (String,)| mdx_safe(&markdown).unwrap())
}

#[test]
fn a_file_keeps_its_date() -> Result<(), GoldenError> {
    check(
        cases!("content/written-date"),
        |(file,): (Option<String>,)| file.as_deref().and_then(written_date),
    )
}

#[test]
fn a_file_has_the_id_git_gives_it() -> Result<(), GoldenError> {
    check(cases!("content/git-id"), |(content,): (String,)| {
        git_blob_id(&content)
    })
}
