// SPDX-License-Identifier: Apache-2.0
//! What the articles of a project are about: read with their defaults, and saved field by field.

use ever_pinler_db::{DbErr, TenantTxn};
use ever_pinler_projects_api::ProjectId;
use sea_orm::ActiveValue::Set;
use sea_orm::entity::prelude::*;
use sea_orm::sea_query::OnConflict;
use time::OffsetDateTime;

use crate::tables::kinds::Period;
use crate::tables::settings;

/// How often a save reads the settings again when another save came between.
const TRIES: usize = 5;

/// What a person decides about the articles. A change of one of them raises the revision.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Choices {
    pub(crate) audience: String,
    pub(crate) cover: Vec<String>,
    pub(crate) avoid: Vec<String>,
    pub(crate) excluded_competitors: Vec<String>,
    /// None follows the language of the project.
    pub(crate) language: Option<String>,
    pub(crate) pace_count: i32,
    pub(crate) pace_period: Period,
    pub(crate) autopilot: bool,
    pub(crate) nofollow_external_links: bool,
    pub(crate) followed_domains: Vec<String>,
    /// 0, 7 or 30.
    pub(crate) link_refresh_days: i32,
}

/// The settings of a project as they are kept, or the defaults of one that never saved any.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Settings {
    /// 0 until the first save.
    pub(crate) revision: i32,
    pub(crate) choices: Choices,
    pub(crate) link_refresh_due_at: Option<OffsetDateTime>,
    /// When they were first and last saved.
    pub(crate) saved: Option<(OffsetDateTime, OffsetDateTime)>,
}

impl From<settings::Model> for Settings {
    fn from(row: settings::Model) -> Self {
        Self {
            revision: row.revision,
            link_refresh_due_at: row.link_refresh_due_at,
            saved: Some((row.created_at, row.updated_at)),
            choices: Choices {
                audience: row.audience,
                cover: row.cover,
                avoid: row.avoid,
                excluded_competitors: row.excluded_competitors,
                language: row.language,
                pace_count: row.pace_count,
                pace_period: row.pace_period,
                autopilot: row.autopilot,
                nofollow_external_links: row.nofollow_external_links,
                followed_domains: row.followed_domains,
                link_refresh_days: row.link_refresh_days,
            },
        }
    }
}

impl Choices {
    fn write_into(self, row: &mut settings::ActiveModel) {
        row.audience = Set(self.audience);
        row.cover = Set(self.cover);
        row.avoid = Set(self.avoid);
        row.excluded_competitors = Set(self.excluded_competitors);
        row.language = Set(self.language);
        row.pace_count = Set(self.pace_count);
        row.pace_period = Set(self.pace_period);
        row.autopilot = Set(self.autopilot);
        row.nofollow_external_links = Set(self.nofollow_external_links);
        row.followed_domains = Set(self.followed_domains);
        row.link_refresh_days = Set(self.link_refresh_days);
    }
}

/// The settings of a project, or the defaults.
pub(crate) async fn find(txn: &TenantTxn, project: ProjectId) -> Result<Settings, DbErr> {
    let row = row_of(txn, project).await?;
    Ok(row.map_or_default(Settings::from))
}

/// Saves what `change` makes of the settings as they are now. A save that changes nothing keeps the revision. Two saves
/// may race: the later one changes what the earlier one kept. Nothing when others kept saving all the while.
pub(crate) async fn save(
    txn: &TenantTxn,
    project: ProjectId,
    change: impl Fn(&mut Choices),
    now: OffsetDateTime,
) -> Result<Option<Settings>, DbErr> {
    for _ in 0..TRIES {
        let Some(current) = row_of(txn, project).await? else {
            let mut first = Choices::default();
            change(&mut first);
            if insert_first(txn, project, first, now).await? {
                return find(txn, project).await.map(Some);
            }
            continue;
        };
        let current = Settings::from(current);
        let mut next = current.choices.clone();
        change(&mut next);
        if next == current.choices {
            return Ok(Some(current));
        }
        if update(txn, project, &current, next, now).await? {
            return find(txn, project).await.map(Some);
        }
    }
    Ok(None)
}

async fn row_of(txn: &TenantTxn, project: ProjectId) -> Result<Option<settings::Model>, DbErr> {
    let of_workspace = settings::Column::WorkspaceId.eq(txn.scope().workspace().uuid());
    let found = settings::Entity::find_by_id(project.uuid()).filter(of_workspace);
    found.one(txn.conn()).await
}

/// Whether this save made the row. Another first save may have been faster.
async fn insert_first(
    txn: &TenantTxn,
    project: ProjectId,
    choices: Choices,
    now: OffsetDateTime,
) -> Result<bool, DbErr> {
    let mut row = settings::ActiveModel {
        project_id: Set(project.uuid()),
        workspace_id: Set(txn.scope().workspace().uuid()),
        revision: Set(1),
        link_refresh_due_at: Set(first_read(choices.link_refresh_days, now)),
        created_at: Set(now),
        updated_at: Set(now),
        ..Default::default()
    };
    choices.write_into(&mut row);
    let keep_the_other = OnConflict::column(settings::Column::ProjectId)
        .do_nothing()
        .to_owned();
    let insert = settings::Entity::insert(row).on_conflict(keep_the_other);
    let inserted = insert.exec_without_returning(txn.conn()).await?;
    Ok(inserted == 1)
}

/// Whether the settings still had the revision this save read.
async fn update(
    txn: &TenantTxn,
    project: ProjectId,
    current: &Settings,
    next: Choices,
    now: OffsetDateTime,
) -> Result<bool, DbErr> {
    let mut row = settings::ActiveModel {
        revision: Set(current.revision.saturating_add(1)),
        updated_at: Set(now),
        ..Default::default()
    };
    if next.link_refresh_days != current.choices.link_refresh_days {
        row.link_refresh_due_at = Set(first_read(next.link_refresh_days, now));
    }
    next.write_into(&mut row);
    let update = settings::Entity::update_many()
        .set(row)
        .filter(settings::Column::WorkspaceId.eq(txn.scope().workspace().uuid()))
        .filter(settings::Column::ProjectId.eq(project.uuid()))
        .filter(settings::Column::Revision.eq(current.revision));
    let saved = update.exec(txn.conn()).await?;
    Ok(saved.rows_affected == 1)
}

/// Turning the scheduled reads of pages on starts with a read right away. Turning them off clears the next one.
fn first_read(days: i32, now: OffsetDateTime) -> Option<OffsetDateTime> {
    (days > 0).then_some(now)
}
