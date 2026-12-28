// SPDX-License-Identifier: Apache-2.0
//! Answers asked before, read from an export file: one JSON object per line, each a stored answer with the project it
//! belongs to. A self-hosted install writes such a file; the tests of the import read the one in `fixtures/`.
//!
//! The cursor is the place in the project's list, so a page read twice from one cursor is the same page.

use std::collections::BTreeMap;
use std::sync::Arc;

use ever_pinler_answer_history_api::{
    AnswerHistory, HistoryCount, HistoryPage, StoredAnswer, StoredAnswers, checked_limit, in_order,
};
use ever_pinler_core::async_trait;
use ever_pinler_core::contract::{Answer, Call, CallError};
use ever_pinler_core::name::PluginId;
use ever_pinler_plugin_api::Version;
use ever_pinler_plugin_api::manifest::Manifest;
use ever_pinler_plugin_api::plugin::{Plugin, Registrar};
use serde::Deserialize;

/// The export the tests of the import read.
pub const SAMPLE: &str = include_str!("../fixtures/export.jsonl");

/// What starts every cursor of this source.
const CURSOR: &str = "line-";

#[derive(Deserialize)]
struct Line {
    project: String,
    #[serde(flatten)]
    answer: StoredAnswer,
}

/// The answers of one export, by project, each list in the order of the contract.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ExportFile {
    projects: BTreeMap<String, Vec<StoredAnswer>>,
}

impl ExportFile {
    /// The answers these lines hold. Empty lines are passed over.
    ///
    /// # Errors
    ///
    /// When a line is no stored answer, or an id stands twice in one project, with the number of the line.
    pub fn read(text: &str) -> Result<Self, String> {
        let mut projects: BTreeMap<String, Vec<StoredAnswer>> = BTreeMap::new();
        let lines = text
            .lines()
            .enumerate()
            .filter(|(_, line)| !line.trim().is_empty());
        for (number, line) in lines {
            let read: Line = serde_json::from_str(line)
                .map_err(|error| format!("line {}: {error}", number + 1))?;
            let answers = projects.entry(read.project).or_default();
            let twice = answers
                .iter()
                .any(|one| one.source_id == read.answer.source_id);
            if twice {
                return Err(format!(
                    "line {}: {} stands twice",
                    number + 1,
                    read.answer.source_id
                ));
            }
            answers.push(read.answer);
        }
        for answers in projects.values_mut() {
            in_order(answers);
        }
        Ok(Self { projects })
    }

    fn of(&self, project: &str) -> &[StoredAnswer] {
        self.projects.get(project).map_or(&[], Vec::as_slice)
    }
}

/// The source over one export.
#[derive(Debug, Clone)]
pub struct FileHistory(Arc<ExportFile>);

impl FileHistory {
    /// The source over this export.
    #[must_use]
    pub fn new(file: ExportFile) -> Self {
        Self(Arc::new(file))
    }
}

fn place_of(cursor: Option<&str>, length: usize) -> Answer<usize> {
    let Some(cursor) = cursor else {
        return Ok(0);
    };
    let place = cursor
        .strip_prefix(CURSOR)
        .and_then(|place| place.parse().ok());
    let place = place.filter(|place| *place <= length);
    place.ok_or_else(|| {
        CallError::permanent(
            "unknown_cursor",
            format!("{cursor:?} is no cursor of this export"),
        )
    })
}

#[async_trait]
impl AnswerHistory for FileHistory {
    async fn list(&self, _: &Call, page: HistoryPage) -> Answer<StoredAnswers> {
        let limit = checked_limit(page.limit)?;
        let all = self.0.of(&page.project);
        let start = place_of(page.cursor.as_deref(), all.len())?;
        let end = start.saturating_add(limit).min(all.len());
        let next = (end < all.len()).then(|| format!("{CURSOR}{end}"));
        Ok(StoredAnswers {
            answers: all[start..end].to_vec(),
            next,
        })
    }

    async fn count(&self, _: &Call, count: HistoryCount) -> Answer<u64> {
        let all = self.0.of(&count.project);
        let since = all
            .iter()
            .filter(|one| count.since.is_none_or(|since| one.asked_at >= since))
            .count();
        Ok(u64::try_from(since).unwrap_or(u64::MAX))
    }
}

/// The plugin around a [`FileHistory`].
#[derive(Debug, Clone)]
pub struct HistoryFile(pub FileHistory);

#[async_trait]
impl Plugin for HistoryFile {
    fn manifest(&self) -> Manifest {
        Manifest::plugin(
            PluginId::from_static("ever.history.file"),
            "Answers from an export",
            "Reads the answers of an export file of a self-hosted install.",
            Version::new(0, 1, 0),
        )
        .provides::<dyn AnswerHistory>()
    }

    fn register(&self, registrar: &mut Registrar) {
        let history = self.0.clone();
        registrar.provide::<dyn AnswerHistory>(move |_| Ok(Arc::new(history.clone())));
    }
}

#[cfg(test)]
mod tests {
    use ever_pinler_plugin_api::plugin::registration_problems;

    use super::*;

    #[test]
    fn it_registers_what_its_manifest_says() {
        let file = ExportFile::read(SAMPLE).expect("the sample of the crate");
        let plugin = HistoryFile(FileHistory::new(file));
        assert_eq!(registration_problems(&plugin), Vec::<String>::new());
        let platform = Version::parse(ever_pinler_core::PLATFORM_VERSION).expect("a version");
        assert_eq!(plugin.manifest().problems(&platform), Vec::<String>::new());
    }

    #[test]
    fn a_line_that_is_no_answer_is_named_by_its_number() {
        let first = SAMPLE.lines().next().expect("a line");
        let text = format!("{first}\n\n{{\"project\": \"p\"}}\n");
        let refused = ExportFile::read(&text).expect_err("no answer");
        assert!(refused.starts_with("line 3: "), "{refused}");
        let twice = format!("{first}\n{first}\n");
        let refused = ExportFile::read(&twice).expect_err("twice");
        assert!(
            refused.starts_with("line 2: ") && refused.ends_with("stands twice"),
            "{refused}"
        );
    }
}
