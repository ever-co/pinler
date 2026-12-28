// SPDX-License-Identifier: Apache-2.0
//! Which templates a project has, each with where its texts stand.

use std::collections::BTreeMap;
use std::collections::HashSet;

use ever_pinler_db::{DbErr, TenantTxn};
use ever_pinler_projects_api::ProjectId;
use sea_orm::entity::prelude::*;
use sea_orm::sea_query::{Expr, ExprTrait as _, Func, LikeExpr, SelectStatement};
use sea_orm::{
    Condition, FromQueryResult, JoinType, Order, QueryOrder as _, QuerySelect as _,
    QueryTrait as _, RelationDef, Select,
};
use time::OffsetDateTime;

use crate::tables::kinds::StoredKind;
use crate::tables::{approval, item, text, version};

/// Which templates a list shows.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) enum View {
    /// Those of the project that are not archived.
    #[default]
    All,
    /// Those of them with a version somebody asked a yes for.
    Waiting,
    /// The texts of other parts, such as the confirmation of an audience.
    OfOthers,
    /// The archived ones.
    Archived,
    /// Every one, wherever it is.
    Any,
}

/// What somebody looks for.
#[derive(Debug, Clone, Default)]
pub(crate) struct Filter {
    pub(crate) view: View,
    pub(crate) kind: Option<StoredKind>,
    pub(crate) language: Option<String>,
    pub(crate) goal: Option<String>,
    /// Words of the name or the description.
    pub(crate) words: Option<String>,
    /// Only these, whichever of them are there.
    pub(crate) chosen: Option<Vec<Uuid>>,
}

/// Which part of a list somebody wants.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Page {
    pub(crate) limit: u64,
    pub(crate) offset: u64,
}

/// A template with its texts, in the order of their languages.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Line {
    pub(crate) item: item::Model,
    pub(crate) texts: Vec<InLanguage>,
}

/// Where the text of a template stands in one language.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct InLanguage {
    pub(crate) language: String,
    pub(crate) revision: i32,
    pub(crate) changed_by: Json,
    pub(crate) changed_at: OffsetDateTime,
    /// The version in use, with its number.
    pub(crate) approved: Option<(Uuid, i32)>,
    /// Whether the draft says something else than that version.
    pub(crate) has_newer_draft: bool,
    /// Whether a person ever approved a version of it. Without one in use, somebody took the approval back.
    pub(crate) was_approved: bool,
}

/// How many templates have each goal, those without one under nothing.
pub(crate) type Goals = BTreeMap<Option<String>, u64>;

fn in_project(txn: &TenantTxn, project: ProjectId) -> Select<item::Entity> {
    item::Entity::find()
        .filter(item::Column::WorkspaceId.eq(txn.scope().workspace().uuid()))
        .filter(item::Column::ProjectId.eq(project.uuid()))
}

/// A template of a project.
pub(crate) async fn find(
    txn: &TenantTxn,
    project: ProjectId,
    id: Uuid,
) -> Result<Option<item::Model>, DbErr> {
    let found = in_project(txn, project).filter(item::Column::Id.eq(id));
    found.one(txn.conn()).await
}

/// How many templates of its own a project has in use.
pub(crate) async fn count_live(txn: &TenantTxn, project: ProjectId) -> Result<u64, DbErr> {
    let live = in_project(txn, project).filter(shown_in(View::All));
    live.count(txn.conn()).await
}

/// The keys of the names in use, for names that have to be new.
pub(crate) async fn names_in_use(
    txn: &TenantTxn,
    project: ProjectId,
) -> Result<HashSet<String>, DbErr> {
    let names = in_project(txn, project)
        .filter(shown_in(View::All))
        .select_only()
        .column(item::Column::NameKey);
    let names: Vec<String> = names.into_tuple().all(txn.conn()).await?;
    Ok(names.into_iter().collect())
}

/// The templates somebody looks for, the last changed first. It is one query, however many there are.
pub(crate) async fn list(
    txn: &TenantTxn,
    project: ProjectId,
    filter: &Filter,
    page: Page,
) -> Result<Vec<Line>, DbErr> {
    let shown = looked_for(in_project(txn, project), filter)
        .select_only()
        .column(item::Column::Id)
        .order_by_desc(item::Column::ChangedAt)
        .order_by_desc(item::Column::Id)
        .limit(page.limit)
        .offset(page.offset)
        .into_query();
    let rows = with_texts(in_project(txn, project).filter(item::Column::Id.in_subquery(shown)));
    Ok(lines(rows.all(txn.conn()).await?))
}

/// These templates with their texts, the last changed first.
pub(crate) async fn lines_of(txn: &TenantTxn, ids: &[Uuid]) -> Result<Vec<Line>, DbErr> {
    let chosen = item::Entity::find()
        .filter(item::Column::WorkspaceId.eq(txn.scope().workspace().uuid()))
        .filter(item::Column::Id.is_in(ids.iter().copied()));
    Ok(lines(with_texts(chosen).all(txn.conn()).await?))
}

/// How many templates somebody looks for, by their goal. The filter for a goal is left out, so that a person sees what
/// another one would show.
pub(crate) async fn goals(
    txn: &TenantTxn,
    project: ProjectId,
    filter: &Filter,
) -> Result<Goals, DbErr> {
    let any = Filter {
        goal: None,
        ..filter.clone()
    };
    let counted = looked_for(in_project(txn, project), &any)
        .select_only()
        .column(item::Column::Goal)
        .column_as(item::Column::Id.count(), "templates")
        .group_by(item::Column::Goal);
    let counted: Vec<(Option<String>, i64)> = counted.into_tuple().all(txn.conn()).await?;
    let counted = counted
        .into_iter()
        .map(|(goal, count)| (goal, u64::try_from(count).unwrap_or_default()));
    Ok(counted.collect())
}

fn shown_in(view: View) -> Condition {
    let own = item::Column::OwnerId.is_null();
    let live = item::Column::ArchivedAt.is_null();
    match view {
        View::All => Condition::all().add(own).add(live),
        View::Waiting => Condition::all()
            .add(own)
            .add(live)
            .add(Expr::exists(texts_that_wait())),
        View::OfOthers => Condition::all().add(item::Column::OwnerId.is_not_null()),
        View::Archived => Condition::all()
            .add(own)
            .add(item::Column::ArchivedAt.is_not_null()),
        View::Any => Condition::all(),
    }
}

fn looked_for(from: Select<item::Entity>, filter: &Filter) -> Select<item::Entity> {
    let mut found = from.filter(shown_in(filter.view));
    if let Some(chosen) = &filter.chosen {
        found = found.filter(item::Column::Id.is_in(chosen.iter().copied()));
    }
    if let Some(kind) = filter.kind {
        found = found.filter(item::Column::Kind.eq(kind));
    }
    if let Some(goal) = &filter.goal {
        found = found.filter(item::Column::Goal.eq(goal));
    }
    if let Some(language) = &filter.language {
        let written = texts_of_the_item()
            .filter(text::Column::Language.eq(language))
            .into_query();
        found = found.filter(Expr::exists(written));
    }
    if let Some(words) = &filter.words {
        let pattern = format!("%{}%", literal(&words.to_lowercase()));
        let holds = |column: item::Column| {
            let lower = Expr::expr(Func::lower(column.into_expr()));
            lower.like(LikeExpr::new(pattern.clone()).escape('!'))
        };
        let either = Condition::any()
            .add(holds(item::Column::Name))
            .add(holds(item::Column::Description));
        found = found.filter(either);
    }
    found
}

/// `LIKE` with its own marks taken literally.
fn literal(text: &str) -> String {
    let mut escaped = String::with_capacity(text.len());
    for letter in text.chars() {
        if matches!(letter, '%' | '_' | '!') {
            escaped.push('!');
        }
        escaped.push(letter);
    }
    escaped
}

/// The texts of the template that the query around this one stands at.
fn texts_of_the_item() -> Select<text::Entity> {
    text::Entity::find()
        .select_only()
        .column(text::Column::ItemId)
        .filter(same(text::Column::WorkspaceId, item::Column::WorkspaceId))
        .filter(same(text::Column::ItemId, item::Column::Id))
}

fn texts_that_wait() -> SelectStatement {
    texts_of_the_item()
        .filter(text::Column::AskedVersionId.is_not_null())
        .into_query()
}

fn same<A: ColumnTrait, B: ColumnTrait>(one: A, other: B) -> Expr {
    one.into_expr().equals(other.as_column_ref())
}

fn its_texts() -> RelationDef {
    item::Entity::belongs_to(text::Entity)
        .from((item::Column::WorkspaceId, item::Column::Id))
        .to((text::Column::WorkspaceId, text::Column::ItemId))
        .into()
}

fn version_in_use() -> RelationDef {
    text::Entity::belongs_to(version::Entity)
        .from((text::Column::WorkspaceId, text::Column::ApprovedVersionId))
        .to((version::Column::WorkspaceId, version::Column::Id))
        .into()
}

/// Whether a draft differs from the version in use.
fn says_something_else() -> Expr {
    let differs = |draft: text::Column, saved: version::Column| {
        Expr::col(draft.as_column_ref()).ne(Expr::col(saved.as_column_ref()))
    };
    differs(text::Column::Subject, version::Column::Subject)
        .or(differs(text::Column::Preview, version::Column::Preview))
        .or(differs(text::Column::Blocks, version::Column::Blocks))
}

/// Whether a person ever approved a version of the text that the query around this one stands at.
fn was_approved() -> Expr {
    let of_a_version = approval::Entity::belongs_to(version::Entity)
        .from((approval::Column::WorkspaceId, approval::Column::VersionId))
        .to((version::Column::WorkspaceId, version::Column::Id));
    let approvals = approval::Entity::find()
        .select_only()
        .column(approval::Column::Id)
        .join(JoinType::InnerJoin, of_a_version.into())
        .filter(same(
            version::Column::WorkspaceId,
            text::Column::WorkspaceId,
        ))
        .filter(same(version::Column::ItemId, text::Column::ItemId))
        .filter(same(version::Column::Language, text::Column::Language));
    Expr::exists(approvals.into_query())
}

/// One text of a template beside it, or the template alone when it has none.
#[derive(Debug, FromQueryResult)]
struct Row {
    #[sea_orm(nested)]
    item: item::Model,
    text_language: Option<String>,
    text_revision: Option<i32>,
    text_changed_by: Option<Json>,
    text_changed_at: Option<OffsetDateTime>,
    approved_id: Option<Uuid>,
    approved_number: Option<i32>,
    has_newer_draft: Option<bool>,
    was_approved: bool,
}

fn with_texts(items: Select<item::Entity>) -> sea_orm::Selector<sea_orm::SelectModel<Row>> {
    items
        .join(JoinType::LeftJoin, its_texts())
        .join(JoinType::LeftJoin, version_in_use())
        .column_as(text::Column::Language, "text_language")
        .column_as(text::Column::Revision, "text_revision")
        .column_as(text::Column::ChangedBy, "text_changed_by")
        .column_as(text::Column::ChangedAt, "text_changed_at")
        .column_as(version::Column::Id, "approved_id")
        .column_as(version::Column::Number, "approved_number")
        .expr_as(says_something_else(), "has_newer_draft")
        .expr_as(was_approved(), "was_approved")
        .order_by(item::Column::ChangedAt, Order::Desc)
        .order_by(item::Column::Id, Order::Desc)
        .order_by(text::Column::Language, Order::Asc)
        .into_model()
}

/// The rows of one template stand together.
fn lines(rows: Vec<Row>) -> Vec<Line> {
    let mut lines: Vec<Line> = Vec::new();
    for row in rows {
        let text = in_language(&row);
        match lines.last_mut() {
            Some(last) if last.item.id == row.item.id => last.texts.extend(text),
            _ => lines.push(Line {
                item: row.item,
                texts: text.into_iter().collect(),
            }),
        }
    }
    lines
}

fn in_language(row: &Row) -> Option<InLanguage> {
    Some(InLanguage {
        language: row.text_language.clone()?,
        revision: row.text_revision?,
        changed_by: row.text_changed_by.clone()?,
        changed_at: row.text_changed_at?,
        approved: row.approved_id.zip(row.approved_number),
        has_newer_draft: row.has_newer_draft.unwrap_or_default(),
        was_approved: row.was_approved,
    })
}
