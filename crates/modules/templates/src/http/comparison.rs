// SPDX-License-Identifier: Apache-2.0
//! What is different between two versions of a text, as the API answers it.

use axum::Json;
use axum::extract::State;
use ever_pinler_auth::SignedIn;
use ever_pinler_core::problem::{FieldProblem, Problem};
use ever_pinler_http::{ApiResult, Path, Query};
use ever_pinler_module_api::ModuleContext;
use serde::{Deserialize, Serialize};
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use super::items::{Found, found};
use super::refusals::no_version;
use super::versions::{Standing, VersionView};
use super::who::Names;
use crate::aside::aside;
use crate::tables::version;
use crate::texts::{self, StoredWords};
use crate::versions::{self, BlockChange, BlockKind, Head, Other, Told, What, compare};

#[derive(Debug, Clone, Copy, Default, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub(super) struct With {
    /// The older version. When left out it is the one in use, or the version before when this one is in use or none is.
    with: Option<Uuid>,
}

/// Whether some words stayed, went or came.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "kebab-case")]
#[schema(as = TemplateWordsChange)]
pub(super) enum ToldView {
    Same,
    Removed,
    Added,
}

/// Words that follow each other, all of them the same, removed or added. A field reads as it does in Markdown.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
#[schema(as = TemplateStretch)]
pub(super) struct StretchView {
    change: ToldView,
    text: String,
}

/// An address a link leads to.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
#[schema(as = TemplateLinkChange)]
pub(super) struct LinkChangeView {
    change: ToldView,
    address: String,
}

/// What became of a block.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "kebab-case")]
#[schema(as = TemplateBlockFate)]
pub(super) enum WhatView {
    Same,
    Added,
    Removed,
    Changed,
}

/// What a block is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "kebab-case")]
#[schema(as = TemplateBlockKind)]
pub(super) enum BlockKindView {
    Heading,
    Text,
    List,
    Quote,
    Button,
    Picture,
    Line,
    Space,
    Columns,
    Personal,
}

/// What can be different about a block beside its words and links.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "kebab-case")]
#[schema(as = TemplateBlockDifference)]
pub(super) enum OtherView {
    /// When it shows.
    Condition,
    /// Bold, italic, size, height, numbers, how many columns, or the words a link stands on.
    Look,
    /// It is another picture.
    Picture,
    /// What a sentence written for one person should be about.
    Instruction,
}

/// What became of a block. One that is the same has no words here.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
#[schema(as = TemplateBlockChange)]
pub(super) struct BlockChangeView {
    change: WhatView,
    /// Its place, counted from 1, such as blocks.3 or blocks.3.columns.1.2. For a removed one, its place before.
    place: String,
    kind: BlockKindView,
    words: Vec<StretchView>,
    links: Vec<LinkChangeView>,
    others: Vec<OtherView>,
}

/// What is different between two versions of a text.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
#[schema(as = TemplateComparison)]
pub(super) struct ComparisonView {
    /// The older version. Null when there is none, and then everything is new.
    #[schema(required = true)]
    before: Option<VersionView>,
    after: VersionView,
    subject: Vec<StretchView>,
    preview: Vec<StretchView>,
    /// The blocks in the order of the newer version, the removed ones where they stood.
    blocks: Vec<BlockChangeView>,
}

/// Compare a version of a template with an older one
#[utoipa::path(
    get,
    path = "/v1/projects/{id}/templates/{templateId}/versions/{versionId}/compare",
    operation_id = "compareTemplateVersions",
    tag = "Templates",
    params(
        ("id" = Uuid, Path, description = "The project."),
        ("templateId" = Uuid, Path, description = "The template."),
        ("versionId" = Uuid, Path, description = "The newer version."),
        With,
    ),
    responses((status = 200, description = "Successful response.", body = ComparisonView))
)]
pub(super) async fn compare_template_versions(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path((id, template, version)): Path<(Uuid, Uuid, Uuid)>,
    Query(asked): Query<With>,
) -> ApiResult<Json<ComparisonView>> {
    let Found { txn, row, .. } = found(&cx, &caller, id, template).await?;
    let after = versions::find(&txn, &row, version).await?;
    let after = after.ok_or_else(no_version)?;
    let draft = texts::find(&txn, row.id, &after.language).await?;
    let in_use = draft.and_then(|draft| draft.approved_version_id);
    let before = match asked.with.or(in_use.filter(|version| *version != after.id)) {
        Some(before) => {
            let before = versions::find(&txn, &row, before).await?;
            Some(before.ok_or_else(no_version)?)
        }
        None => versions::before(&txn, &row, &after).await?,
    };
    if before
        .as_ref()
        .is_some_and(|one| one.language != after.language)
    {
        return Err(another_language().into());
    }
    let shown: Vec<Head> = before.iter().chain([&after]).map(Into::into).collect();
    let ids: Vec<Uuid> = shown.iter().map(|version| version.id).collect();
    let said = versions::last_words(&txn, &ids).await?;
    txn.rollback().await?;
    let standing = Standing::new(in_use.into_iter().collect(), said);
    let names = Names::of(&cx, &caller, &standing.people(&shown)).await;
    let compared = compared(before.as_ref(), &after, &standing, &names).await?;
    Ok(Json(compared))
}

fn another_language() -> Problem {
    let wrong = FieldProblem {
        path: "with".to_owned(),
        message: "must be a version in the same language".to_owned(),
    };
    Problem::invalid("Check the request.", vec![wrong])
}

/// The answer for two versions that were read.
pub(super) async fn compared(
    before: Option<&version::Model>,
    after: &version::Model,
    standing: &Standing,
    names: &Names,
) -> ApiResult<ComparisonView> {
    let words = |version| StoredWords::of_version(version).read();
    let (old, new) = (before.map(words).transpose()?, words(after)?);
    let difference = aside(move || compare(old.as_ref(), &new)).await?;
    Ok(ComparisonView {
        before: before.map(|version| standing.view(version.into(), names)),
        after: standing.view(after.into(), names),
        subject: stretches(difference.subject),
        preview: stretches(difference.preview),
        blocks: difference.blocks.into_iter().map(Into::into).collect(),
    })
}

fn stretches(words: Vec<versions::Stretch>) -> Vec<StretchView> {
    let view = |one: versions::Stretch| StretchView {
        change: one.told.into(),
        text: one.text,
    };
    words.into_iter().map(view).collect()
}

impl From<BlockChange> for BlockChangeView {
    fn from(change: BlockChange) -> Self {
        let links = change.links.into_iter().map(|link| LinkChangeView {
            change: link.told.into(),
            address: link.address,
        });
        let is_same = change.what == What::Same;
        Self {
            change: change.what.into(),
            place: change.place,
            kind: change.kind.into(),
            words: if is_same {
                Vec::new()
            } else {
                stretches(change.words)
            },
            links: links.filter(|_| !is_same).collect(),
            others: change.others.into_iter().map(Into::into).collect(),
        }
    }
}

impl From<Told> for ToldView {
    fn from(told: Told) -> Self {
        match told {
            Told::Same => Self::Same,
            Told::Removed => Self::Removed,
            Told::Added => Self::Added,
        }
    }
}

impl From<What> for WhatView {
    fn from(what: What) -> Self {
        match what {
            What::Same => Self::Same,
            What::Added => Self::Added,
            What::Removed => Self::Removed,
            What::Changed => Self::Changed,
        }
    }
}

impl From<Other> for OtherView {
    fn from(other: Other) -> Self {
        match other {
            Other::Condition => Self::Condition,
            Other::Look => Self::Look,
            Other::Picture => Self::Picture,
            Other::Instruction => Self::Instruction,
        }
    }
}

impl From<BlockKind> for BlockKindView {
    fn from(kind: BlockKind) -> Self {
        match kind {
            BlockKind::Heading => Self::Heading,
            BlockKind::Text => Self::Text,
            BlockKind::List => Self::List,
            BlockKind::Quote => Self::Quote,
            BlockKind::Button => Self::Button,
            BlockKind::Picture => Self::Picture,
            BlockKind::Line => Self::Line,
            BlockKind::Space => Self::Space,
            BlockKind::Columns => Self::Columns,
            BlockKind::Personal => Self::Personal,
        }
    }
}
