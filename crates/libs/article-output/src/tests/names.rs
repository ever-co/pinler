// SPDX-License-Identifier: Apache-2.0
//! The names of repositories, folders, branches and files, and the old tests of the files.

use ever_pinler_golden_cases::{GoldenError, cases, check_refusals};
use serde::Deserialize;
use serde_json::{Value, json};

use super::files::FileFields;
use super::without_guard;
use crate::file::{
    FileExtension, article_path, checked_branch, checked_folder, checked_repository, git_blob_id,
    mdx_safe, sync_branch, written_date,
};
use crate::tool::tool_page;

fn answer(function: &str, arguments: &[Value]) -> Result<Value, String> {
    let text = |index: usize| {
        arguments
            .get(index)
            .and_then(Value::as_str)
            .unwrap_or("not a text")
    };
    let extension = |index: usize| {
        let given = arguments.get(index).map(FileExtension::deserialize);
        given.and_then(Result::ok).unwrap_or_default()
    };
    let checked = match function {
        "checkedRepository" => checked_repository(text(0)),
        "checkedFolder" => checked_folder(text(0)),
        "checkedBranch" => checked_branch(text(0)),
        "articlePath" => Ok(article_path(text(0), text(1), extension(2))),
        "syncBranch" => Ok(sync_branch(text(0), text(1))),
        "mdxSafe" => Ok(mdx_safe(text(0)).unwrap()),
        "toolDocument" => Ok(without_guard(&tool_page(text(0)))),
        "gitBlobSha" => Ok(git_blob_id(text(0))),
        "writtenDate" => return Ok(json!(written_date(text(0)))),
        "articleFile" => {
            let fields = arguments.first().map(FileFields::deserialize);
            let fields = fields.and_then(Result::ok).ok_or("the fields of a file")?;
            Ok(fields.file(true, extension(1)))
        }
        other => return Err(format!("{other} is not a function this test knows")),
    };
    checked
        .map(Value::from)
        .map_err(|refusal| refusal.to_string())
}

#[test]
fn names_stay_inside_the_repository() -> Result<(), GoldenError> {
    check_refusals(cases!("content/file-names"), |input: Vec<Value>| {
        let (function, arguments) = input.split_first().ok_or("no function")?;
        answer(function.as_str().unwrap_or_default(), arguments)
    })
}

#[test]
fn the_old_tests_of_files_get_the_same_answers() -> Result<(), GoldenError> {
    check_refusals(
        cases!("content/old-article-file"),
        |(function, arguments): (String, Vec<Value>)| answer(&function, &arguments),
    )
}
