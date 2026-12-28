// SPDX-License-Identifier: Apache-2.0
//! The import of answers asked before. Each source a project imports from is read page by page from where its last
//! read ended, and again every hour, so the project keeps in step with it. Each answer is kept once, as an imported
//! answer of its engine, prompt and market, and is read as a sampled one is. While the project is paused its sources are
//! not read.

use std::collections::{BTreeSet, HashMap};
use std::sync::Arc;
use std::time::Duration;

use ever_pinler_answer_history_api::{AnswerHistory, HistoryPage, LARGEST_PAGE, StoredAnswer};
use ever_pinler_core::async_trait;
use ever_pinler_core::name::JobKind;
use ever_pinler_core::principal::Workspace;
use ever_pinler_core::scope::TenantScope;
use ever_pinler_db::{DbErr, TenantTxn};
use ever_pinler_jobs::{Job, JobDecl, JobError, JobHandler, NewJob};
use ever_pinler_module_api::{ModuleContext, PartState, Unavailable};
use uuid::Uuid;

use crate::domain::caps::day_of;
use crate::domain::imported::{Holdable, holdable, reference};
use crate::domain::prompts::names_brand;
use crate::domain::sampled::kept;
use crate::reading::read_soon;
use crate::store::answers::{Arrived, Origin, keep};
use crate::store::imports::{
    Asked, Moved, Named, engine_for, failed, import_row, kept_already, moved_on, prompt_for,
};
use crate::store::pauses::paused_since;
use crate::store::prompts::brand_names;
use crate::store::retention::retention_of;
use crate::summarising::count_again;
use crate::tables::kinds::{AnswerSource, EngineKind};
use crate::tables::work::import;

pub(crate) const IMPORT: JobKind = JobKind::from_static("import-answers");
/// A turn reads up to ten pages of one source.
const LONGEST: Duration = Duration::from_secs(300);
/// The pages one turn reads; a source with more is read on in the next turn, at once.
const MOST_PAGES: usize = 10;
/// How long a source that was read to its end, or failed, waits for its next read.
const AN_HOUR: Duration = Duration::from_secs(3_600);
const NEXT_HOUR: &str = "the next hourly read of the source";
const MORE_PAGES: &str = "the next pages of the source";
/// The code of an import whose source the workspace no longer has on.
const SOURCE_OFF: &str = "source_off";

/// The kind of job.
pub(crate) fn declared() -> JobDecl<ModuleContext> {
    JobDecl::new(IMPORT, ImportAnswers).limit(LONGEST)
}

/// Reads an import as soon as the transaction that started it is kept.
pub(crate) async fn import_soon(
    cx: &ModuleContext,
    txn: &TenantTxn,
    import: Uuid,
) -> Result<(), DbErr> {
    let job = NewJob::about(IMPORT, import).key(import.to_string());
    cx.jobs().add(txn, job).await?;
    Ok(())
}

/// The sources of answers asked before the workspace has on, by the plugin that reads each.
pub(crate) async fn sources(
    cx: &ModuleContext,
    scope: &TenantScope,
) -> Result<Vec<(String, Arc<dyn AnswerHistory>)>, Unavailable> {
    let found = cx.contributions::<dyn AnswerHistory>(scope).await?;
    let working = found.working.into_iter();
    Ok(working
        .map(|one| (one.part.to_string(), one.contract))
        .collect())
}

/// The name of a plugin for people, or its id where its manifest is not at hand.
pub(crate) fn title_of(states: &[PartState], plugin: &str) -> String {
    let known = states
        .iter()
        .find(|state| state.manifest.id.as_str() == plugin);
    known.map_or_else(|| plugin.to_owned(), |state| state.manifest.title.clone())
}

/// One turn of the import of one source.
pub(crate) struct ImportAnswers;

/// What a page read leaves to do.
enum Turn {
    /// The import was stopped, or its project is paused.
    Gone,
    /// The source has more pages.
    More,
    /// The source was read to its end, or failed: it is read again in an hour.
    Rest,
}

#[async_trait]
impl JobHandler<ModuleContext> for ImportAnswers {
    async fn run(&self, cx: &ModuleContext, job: &Job) -> Result<(), JobError> {
        let (scope, id) = (job.scope()?, job.record()?);
        let Some(workspace) = cx.workspaces().get(scope.workspace()).await? else {
            return Ok(());
        };
        for _ in 0..MOST_PAGES {
            match read_a_page(cx, &scope, &workspace, id).await? {
                Turn::Gone => return Ok(()),
                Turn::More => {}
                Turn::Rest => return Err(JobError::not_now(NEXT_HOUR, AN_HOUR)),
            }
        }
        Err(JobError::not_now(MORE_PAGES, Duration::ZERO))
    }
}

/// Reads the page of the source where the import stands and keeps what is new on it.
async fn read_a_page(
    cx: &ModuleContext,
    scope: &TenantScope,
    workspace: &Workspace,
    id: Uuid,
) -> Result<Turn, JobError> {
    let txn = cx.txn(scope).await?;
    let Some(row) = import_row(&txn, id).await? else {
        return Ok(Turn::Gone);
    };
    if paused_since(&txn, row.project_id).await?.is_some() {
        return Ok(Turn::Gone);
    }
    drop(txn);
    let found = sources(cx, scope).await?;
    let source = found
        .into_iter()
        .find(|(plugin, _)| *plugin == row.plugin_id);
    let Some((_, source)) = source else {
        return rest_after(cx, scope, row, SOURCE_OFF).await;
    };
    let page = HistoryPage {
        project: row.source_project.clone(),
        cursor: row.cursor.clone(),
        limit: LARGEST_PAGE,
    };
    let read = source.list(&cx.call(workspace), page).await;
    let answers = match read {
        Ok(answers) => answers,
        Err(error) => {
            tracing::warn!(plugin = row.plugin_id, code = %error.code, "a source of answers asked before failed");
            return rest_after(cx, scope, row, &error.code).await;
        }
    };
    let txn = cx.txn(scope).await?;
    let kept = keep_page(cx, &txn, &row, &answers.answers).await?;
    let to_the_end = answers.next.is_none();
    let moved = Moved {
        cursor: answers.next.or_else(|| row.cursor.clone()),
        kept,
        to_the_end,
    };
    moved_on(&txn, row, moved, cx.now()).await?;
    txn.commit().await?;
    if to_the_end {
        return Ok(Turn::Rest);
    }
    Ok(Turn::More)
}

async fn rest_after(
    cx: &ModuleContext,
    scope: &TenantScope,
    row: import::Model,
    code: &str,
) -> Result<Turn, JobError> {
    let txn = cx.txn(scope).await?;
    failed(&txn, row, code, cx.now()).await?;
    txn.commit().await?;
    Ok(Turn::Rest)
}

/// The engines and prompts a page names, found once each.
#[derive(Default)]
struct Known {
    engines: HashMap<String, Uuid>,
    prompts: HashMap<(String, String), Uuid>,
}

/// Keeps the answers of a page that are new to the project, and says how many. An answer the tables cannot hold is
/// passed over, and so is one kept already: a source is read again from the page its last read ended on. One of a day
/// whose answers left stays out: it would be read and paid for again every hour, and its day is never counted again.
async fn keep_page(
    cx: &ModuleContext,
    txn: &TenantTxn,
    row: &import::Model,
    answers: &[StoredAnswer],
) -> Result<i64, DbErr> {
    let references: Vec<String> = answers
        .iter()
        .map(|one| reference(&row.plugin_id, &one.source_id))
        .collect();
    let mut seen = kept_already(txn, row.project_id, &references).await?;
    let closed = retention_of(txn, row.project_id)
        .await?
        .and_then(|kept| kept.removed_through);
    let names = brand_names(txn, row.project_id).await?;
    let mut known = Known::default();
    let (mut kept, mut passed_over) = (0, 0);
    let mut days = BTreeSet::new();
    for stored in answers {
        if closed.is_some_and(|closed| day_of(stored.asked_at) <= closed) {
            continue;
        }
        let Some(held) = holdable(&row.plugin_id, stored) else {
            passed_over += 1;
            continue;
        };
        if !seen.insert(held.reference.clone()) {
            continue;
        }
        let branded = names_brand(&held.prompt, &names);
        keep_one(cx, txn, row, stored, &held, branded, &mut known).await?;
        days.insert(day_of(stored.asked_at));
        kept += 1;
    }
    if kept > 0 {
        read_soon(cx, txn, row.project_id).await?;
        count_again(cx, txn, row.project_id, days).await?;
    }
    if passed_over > 0 {
        tracing::warn!(
            plugin = row.plugin_id,
            passed_over,
            "answers asked before that the tables cannot hold were passed over"
        );
    }
    Ok(kept)
}

async fn keep_one(
    cx: &ModuleContext,
    txn: &TenantTxn,
    row: &import::Model,
    stored: &StoredAnswer,
    held: &Holdable,
    branded: bool,
    known: &mut Known,
) -> Result<(), DbErr> {
    let now = cx.now();
    let engine = if let Some(engine) = known.engines.get(&stored.engine) {
        *engine
    } else {
        let named = Named {
            project: row.project_id,
            engine: &stored.engine,
            kind: EngineKind::from(stored.kind),
            plugin: &row.plugin_id,
        };
        let engine = engine_for(txn, cx.ids(), named, now).await?;
        known.engines.insert(stored.engine.clone(), engine);
        engine
    };
    let prompt_key = (held.key.clone(), held.country.clone());
    let prompt = if let Some(prompt) = known.prompts.get(&prompt_key) {
        *prompt
    } else {
        let asked = Asked {
            project: row.project_id,
            text: &held.prompt,
            key: &held.key,
            country: &held.country,
            language: &held.language,
            branded,
        };
        let prompt = prompt_for(txn, cx.ids(), asked, now).await?;
        known.prompts.insert(prompt_key, prompt);
        prompt
    };
    let origin = Origin {
        workspace: row.workspace_id,
        project: row.project_id,
        slot: None,
        prompt,
        engine,
        country: held.country.clone(),
        language: held.language.clone(),
        source: AnswerSource::Imported,
        source_ref: held.reference.clone(),
    };
    let arrived = Arrived {
        origin,
        plugin: &row.plugin_id,
        asked_at: stored.asked_at,
        received_at: stored.received_at,
        stored_at: cx.now(),
        answer: &stored.answer,
        kept: &kept(&stored.answer),
    };
    keep(txn, cx.ids(), arrived).await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use ever_pinler_core::name::PluginId;
    use ever_pinler_plugin_api::Version;
    use ever_pinler_plugin_api::manifest::Manifest;

    use super::*;

    #[test]
    fn a_source_is_named_as_its_plugin_names_itself() {
        let id = PluginId::from_static("ever.history.file");
        let summary = "Reads the answers of an export file.";
        let manifest =
            Manifest::plugin(id, "Answers from an export", summary, Version::new(0, 1, 0));
        let states = [PartState {
            manifest: Arc::new(manifest),
            on: true,
            configured: true,
            more_accounts: Vec::new(),
        }];
        assert_eq!(
            title_of(&states, "ever.history.file"),
            "Answers from an export"
        );
        assert_eq!(title_of(&states, "ever.other"), "ever.other");
    }
}
