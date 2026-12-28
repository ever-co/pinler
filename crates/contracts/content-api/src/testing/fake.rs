// SPDX-License-Identifier: Apache-2.0
//! `content` without a database: the projects and their planned headlines come from a file.
//!
//! The gate of the fake checks the fields, a repeat within the call and a headline the plan already has, the last two
//! by their words without case or punctuation. The real plan has more rules; a caller sees them only as other codes.

use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use async_trait::async_trait;
use ever_pinler_core::contract::{Answer, Call};
use ever_pinler_core::id::WorkspaceId;
use ever_pinler_core::problem::Problem;
use ever_pinler_core::transaction::Transaction;
use ever_pinler_test_utils::{CountedIds, FakeTransaction};
use serde::Deserialize;

use crate::{
    AddedHeadline, ContentPlan, HeadlinesAdded, HeadlinesAsked, LONGEST_BRIEF, LONGEST_HEADLINE,
    LONGEST_QUERY, NewHeadline, ProjectId, SkippedHeadline, project_not_found,
};

/// The file of the built-in fake.
pub const SAMPLE: &str = include_str!("../../fixtures/content.json");

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
struct Project {
    id: ProjectId,
    workspace: WorkspaceId,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
struct Planned {
    project: ProjectId,
    headline: String,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Fixture {
    #[serde(default, rename = "about")]
    _about: String,
    projects: Vec<Project>,
    #[serde(default)]
    headlines: Vec<Planned>,
}

#[derive(Debug)]
struct State {
    projects: Vec<Project>,
    planned: Vec<Planned>,
    asked: Vec<String>,
    made: u64,
}

/// The service of `content` read from a file. A copy shares the same plans.
#[derive(Debug, Clone)]
pub struct FakeContent(Arc<Mutex<State>>);

/// The words of a headline, without case or punctuation.
fn words(headline: &str) -> String {
    let kept = headline.chars().map(|letter| {
        if letter.is_alphanumeric() {
            letter.to_lowercase().collect::<String>()
        } else {
            " ".to_owned()
        }
    });
    let text: String = kept.collect();
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// The rule a field of a headline breaks, or nothing.
fn field_rule(one: &NewHeadline) -> Option<&'static str> {
    let length = |text: &str| text.chars().count();
    if one.headline.trim().is_empty() {
        return Some("empty-headline");
    }
    if length(&one.headline) > LONGEST_HEADLINE {
        return Some("headline-too-long");
    }
    if one
        .brief
        .as_deref()
        .is_some_and(|brief| length(brief) > LONGEST_BRIEF)
    {
        return Some("brief-too-long");
    }
    let long_query = one
        .query
        .as_deref()
        .is_some_and(|query| length(query) > LONGEST_QUERY);
    long_query.then_some("invalid-item")
}

impl FakeContent {
    /// The fake a file describes: the projects with their workspaces, and the headlines already planned.
    ///
    /// # Errors
    ///
    /// When the file is no description of the plans.
    pub fn from_file(text: &str) -> Result<Self, String> {
        let fixture: Fixture = serde_json::from_str(text).map_err(|error| error.to_string())?;
        let state = State {
            projects: fixture.projects,
            planned: fixture.headlines,
            asked: Vec::new(),
            made: 0,
        };
        Ok(Self(Arc::new(Mutex::new(state))))
    }

    /// The built-in fake.
    ///
    /// # Errors
    ///
    /// Never for the file of this crate, which its tests show.
    pub fn sample() -> Result<Self, String> {
        Self::from_file(SAMPLE)
    }

    /// What was asked, one line each: the operation, the project and each headline.
    #[must_use]
    pub fn asked(&self) -> Vec<String> {
        self.state().asked.clone()
    }

    /// The headlines planned for a project, in the order they were added.
    #[must_use]
    pub fn planned(&self, project: ProjectId) -> Vec<String> {
        let state = self.state();
        let own = state.planned.iter().filter(|one| one.project == project);
        own.map(|one| one.headline.clone()).collect()
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

#[async_trait]
impl ContentPlan for FakeContent {
    async fn add_headlines(
        &self,
        call: &Call,
        transaction: &dyn Transaction,
        asked: HeadlinesAsked,
    ) -> Answer<Result<HeadlinesAdded, Problem>> {
        let workspace = call.scope()?.workspace();
        asked.check()?;
        let mut state = self.state();
        let lines = asked
            .headlines
            .iter()
            .map(|one| format!(" | {}", one.headline));
        let line = format!(
            "add-headlines {}{}",
            asked.project.0,
            lines.collect::<String>()
        );
        state.asked.push(line);
        let owned = state
            .projects
            .iter()
            .any(|one| one.id == asked.project && one.workspace == workspace);
        if !owned {
            return Ok(Err(project_not_found()));
        }
        let before = state.planned.len();
        let mut done = HeadlinesAdded::default();
        let mut seen: Vec<String> = Vec::new();
        for (index, one) in asked.headlines.into_iter().enumerate() {
            let index = u32::try_from(index).unwrap_or(u32::MAX);
            let key = words(&one.headline);
            let planned = state
                .planned
                .iter()
                .any(|it| it.project == asked.project && words(&it.headline) == key);
            let rule = field_rule(&one)
                .or_else(|| seen.contains(&key).then_some("duplicate-in-request"))
                .or_else(|| planned.then_some("duplicate-headline"));
            seen.push(key);
            if let Some(code) = rule {
                done.skipped.push(SkippedHeadline {
                    index,
                    text: one.headline,
                    code: code.to_owned(),
                    reason: format!("The fake plan skipped this headline: {code}."),
                });
                continue;
            }
            state.made += 1;
            let id = CountedIds::nth(0xC000 + state.made);
            let headline = one.headline.clone();
            state.planned.push(Planned {
                project: asked.project,
                headline: one.headline,
            });
            done.added.push(AddedHeadline {
                index,
                id,
                headline,
            });
        }
        drop(state);
        let shared = Arc::clone(&self.0);
        FakeTransaction::on_undo(transaction, move || {
            let mut state = shared.lock().unwrap_or_else(PoisonError::into_inner);
            state.planned.truncate(before);
        });
        Ok(Ok(done))
    }
}
