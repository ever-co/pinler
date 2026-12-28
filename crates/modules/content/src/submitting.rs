// SPDX-License-Identifier: Apache-2.0
//! The first version of an article, whoever wrote it: it is kept with its checks, and its headline counts as written.

use ever_pinler_core::id::IdGenerator;
use ever_pinler_core::problem::Problem;
use ever_pinler_db::{DbErr, TenantTxn};
use ever_pinler_projects_api::Project;
use sea_orm::ActiveValue::Set;
use time::OffsetDateTime;

use crate::articles::{NewArticle, NotSaved, create};
use crate::checks::{Checks, Context, of_article};
use crate::drafts::Draft;
use crate::headlines::change;
use crate::settings::{Choices, Settings};
use crate::tables::kinds::{ArticleOrigin, HeadlineState, SourceKind};
use crate::tables::{article, headline};

/// The article somebody hands in for a headline.
pub(crate) struct Submission<'a> {
    pub(crate) project: &'a Project,
    pub(crate) settings: &'a Settings,
    pub(crate) headline: &'a headline::Model,
    pub(crate) draft: Draft,
    pub(crate) origin: ArticleOrigin,
}

/// The article as it was kept, with its headline.
pub(crate) struct Submitted {
    pub(crate) article: article::Model,
    pub(crate) headline: headline::Model,
}

/// Keeps the article, or says in a sentence for a person why it cannot be kept.
pub(crate) async fn submit(
    txn: &TenantTxn,
    submission: Submission<'_>,
    ids: &dyn IdGenerator,
    now: OffsetDateTime,
) -> Result<Result<Submitted, Problem>, DbErr> {
    let Submission {
        project,
        settings,
        headline,
        draft,
        origin,
    } = submission;
    if !matches!(
        headline.state,
        HeadlineState::Scheduled | HeadlineState::Writing
    ) {
        return Ok(Err(not_scheduled(headline.state)));
    }
    let language = settings.choices.language.as_ref();
    let new = NewArticle {
        id: ids.next(),
        version: ids.next(),
        project: project.id,
        headline: headline.id,
        language: language.unwrap_or(&project.language).clone(),
        checks: checks_of(&draft, &settings.choices, headline),
        draft,
        origin,
    };
    let article = match create(txn, new, now).await? {
        Ok(article) => article,
        Err(why) => return Ok(Err(not_saved(why))),
    };
    let written = headline::ActiveModel {
        state: Set(HeadlineState::Written),
        ..Default::default()
    };
    let written = change(txn, headline, written, now).await?;
    Ok(written
        .map(|headline| Submitted { article, headline })
        .map_err(|_| headline_changed()))
}

/// The checks of an article against the settings of today.
pub(crate) fn checks_of(draft: &Draft, choices: &Choices, headline: &headline::Model) -> Checks {
    let source = |kind: SourceKind| {
        let address = headline.source_url.as_deref();
        address.filter(|_| headline.source_kind == Some(kind))
    };
    let context = Context {
        keyword: headline.keyword.as_deref(),
        avoid: &choices.avoid,
        excluded_competitors: &choices.excluded_competitors,
        linkable_domain: None,
        story: source(SourceKind::News),
        video: source(SourceKind::Video),
    };
    of_article(&draft.article(), context)
}

/// What a person reads when a headline in this state cannot get an article.
pub(crate) fn not_scheduled(state: HeadlineState) -> Problem {
    let state = state.name();
    let sentence = format!("Only a scheduled headline can get an article. This one is {state}.");
    Problem::conflict("headline_not_scheduled", sentence)
}

/// What a person reads when an article was not kept.
pub(crate) fn not_saved(why: NotSaved) -> Problem {
    match why {
        NotSaved::SecondArticle => Problem::conflict(
            "headline_has_article",
            "This headline already has an article. Edit the article instead.",
        ),
        NotSaved::SlugTaken => {
            Problem::conflict("slug_taken", "Another article already uses this slug.")
        }
        NotSaved::ChangedMeanwhile => Problem::conflict(
            "article_changed",
            "The article changed meanwhile. Read it again.",
        ),
    }
}

pub(crate) fn headline_changed() -> Problem {
    Problem::conflict(
        "headline_changed",
        "The headline changed meanwhile. Read it again.",
    )
}
