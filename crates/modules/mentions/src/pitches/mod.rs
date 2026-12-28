// SPDX-License-Identifier: Apache-2.0
//! The stored pitches of a project. A step that changes one takes its row by writing it and works from what it holds
//! then. Rows are taken in one order everywhere: the settings of the project, its prospect, the pitch, the thread.

pub(crate) mod facts;
pub(crate) mod version;
pub(crate) mod writes;

use std::collections::{BTreeSet, HashMap};

use ever_pinler_db::{DbErr, TenantTxn};
use ever_pinler_module_api::ModuleContext;
use ever_pinler_projects_api::ProjectId;
use sea_orm::ActiveValue::Set;
use sea_orm::sea_query::{Expr, OnConflict, SelectStatement};
use sea_orm::{
    ColumnTrait as _, Condition, EntityTrait as _, QueryFilter as _, QueryOrder as _,
    QuerySelect as _, QueryTrait as _,
};
use time::OffsetDateTime;
use uuid::Uuid;

use crate::domain::pitches::fields::Fields;
use crate::domain::pitches::kinds::{ConsentRegion, PitchOrigin, PitchState};
use crate::domain::pitches::message::is_approved;
use crate::domain::pitches::refusals::pitch_refusal;
use crate::domain::pitches::sentences::SKIPPED_BEFORE_WRITING;
use crate::domain::pitches::view::{PitchView, ProspectLabel, WritingView};
use crate::domain::threads::kinds::PitchPurpose;
use crate::tables::kinds::ProspectState;
use crate::tables::pitch::{self, Checks};
use crate::tables::{prospect, settings};

/// Which pitches of a project.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct Which {
    pub(crate) state: Option<PitchState>,
    pub(crate) prospect: Option<Uuid>,
}

/// How many pitches are in each state.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct Counts {
    pub(crate) draft: u64,
    pub(crate) approved: u64,
    pub(crate) sent: u64,
    pub(crate) skipped: u64,
}

impl Counts {
    /// How many pitches a list shows, with a state asked for or without.
    pub(crate) const fn shown(self, state: Option<PitchState>) -> u64 {
        match state {
            None => self.draft + self.approved + self.sent + self.skipped,
            Some(PitchState::Draft) => self.draft,
            Some(PitchState::Approved) => self.approved,
            Some(PitchState::Sent) => self.sent,
            Some(PitchState::Skipped) => self.skipped,
        }
    }
}

/// A pitch before its row is there.
#[derive(Debug, Clone)]
pub(crate) struct NewPitch {
    pub(crate) prospect: Uuid,
    pub(crate) thread: Option<Uuid>,
    pub(crate) purpose: PitchPurpose,
    pub(crate) fields: Fields,
    pub(crate) page_text: Option<String>,
    pub(crate) consent_region: Option<ConsentRegion>,
    pub(crate) checks: Checks,
}

/// The pitches of the workspace.
fn own(txn: &TenantTxn) -> Condition {
    Condition::all().add(pitch::Column::WorkspaceId.eq(txn.scope().workspace().uuid()))
}

fn of(txn: &TenantTxn, project: ProjectId) -> Condition {
    own(txn).add(pitch::Column::ProjectId.eq(project.uuid()))
}

/// Writes the changed columns of one pitch.
pub(crate) async fn write(
    txn: &TenantTxn,
    change: pitch::ActiveModel,
) -> Result<pitch::Model, DbErr> {
    pitch::Entity::update(change)
        .validate()?
        .filter(own(txn))
        .exec(txn.conn())
        .await
}

fn is_open() -> Expr {
    pitch::Column::State.is_in(PitchState::OPEN)
}

/// The parts of a stored pitch that can change.
pub(crate) fn fields_of(row: &pitch::Model) -> Fields {
    Fields {
        kind: row.kind,
        recipient: row.recipient.clone(),
        recipient_name: row.recipient_name.clone(),
        target_url: row.target_url.clone(),
        subject: row.subject.clone(),
        body: row.body.clone(),
        footer: row.footer.clone(),
    }
}

/// What the operations answer for a stored pitch.
pub(crate) fn view(row: pitch::Model, prospect: ProspectLabel) -> PitchView {
    PitchView {
        id: row.id,
        prospect_id: row.prospect_id,
        prospect,
        kind: row.kind,
        state: row.state,
        recipient: row.recipient,
        recipient_name: row.recipient_name,
        target_url: row.target_url,
        subject: row.subject,
        body: row.body,
        footer: row.footer,
        consent_region: row.consent_region,
        checks: row.checks.0,
        approved: is_approved(row.approved_hash.as_deref(), &row.content_hash),
        content_hash: row.content_hash,
        approved_at: row.approved_at,
        revision: row.revision,
        origin: row.origin,
        writing: row.writing.map(|last| WritingView::from(last.0)),
        sent_at: row.sent_at,
        sent_via: row.sent_via,
        sent_note: row.sent_note,
        skip_reason: row.skip_reason,
        page_read: row.page_text.is_some(),
        thread_id: row.thread_id,
        purpose: row.purpose,
        site_written_at: None,
        created_at: row.created_at,
        updated_at: row.updated_at,
    }
}

/// The page a prospect is about, as a pitch or a thread names it.
pub(crate) fn label_of(row: &prospect::Model) -> ProspectLabel {
    ProspectLabel {
        address: row.address.clone(),
        host: row.host.clone(),
        title: row.title.clone(),
    }
}

/// The pages of these prospects.
pub(crate) async fn labels(
    txn: &TenantTxn,
    prospects: impl IntoIterator<Item = Uuid>,
) -> Result<HashMap<Uuid, ProspectLabel>, DbErr> {
    let found: Vec<(Uuid, String, String, Option<String>)> = prospect::Entity::find()
        .select_only()
        .column(prospect::Column::Id)
        .column(prospect::Column::Address)
        .column(prospect::Column::Host)
        .column(prospect::Column::Title)
        .filter(prospect::Column::WorkspaceId.eq(txn.scope().workspace().uuid()))
        .filter(prospect::Column::Id.is_in(prospects))
        .into_tuple()
        .all(txn.conn())
        .await?;
    let labels = found.into_iter().map(|(id, address, host, title)| {
        let label = ProspectLabel {
            address,
            host,
            title,
        };
        (id, label)
    });
    Ok(labels.collect())
}

pub(crate) async fn find(
    txn: &TenantTxn,
    project: ProjectId,
    id: Uuid,
) -> Result<Option<pitch::Model>, DbErr> {
    pitch::Entity::find_by_id(id)
        .filter(of(txn, project))
        .one(txn.conn())
        .await
}

/// Takes a pitch for the rest of the transaction and gives it as it is now.
pub(crate) async fn hold(
    txn: &TenantTxn,
    project: ProjectId,
    id: Uuid,
) -> Result<Option<pitch::Model>, DbErr> {
    let this = of(txn, project).add(pitch::Column::Id.eq(id));
    Ok(hold_all(txn, this).await?.into_iter().next())
}

/// Takes a pitch of any project of the workspace, for a job that knows only its id.
pub(crate) async fn hold_by_id(txn: &TenantTxn, id: Uuid) -> Result<Option<pitch::Model>, DbErr> {
    let this = own(txn).add(pitch::Column::Id.eq(id));
    Ok(hold_all(txn, this).await?.into_iter().next())
}

/// Takes every open pitch of a project.
pub(crate) async fn hold_open(
    txn: &TenantTxn,
    project: ProjectId,
) -> Result<Vec<pitch::Model>, DbErr> {
    hold_all(txn, of(txn, project).add(is_open())).await
}

async fn hold_all(txn: &TenantTxn, which: Condition) -> Result<Vec<pitch::Model>, DbErr> {
    pitch::Entity::update_many()
        .col_expr(pitch::Column::Revision, Expr::col(pitch::Column::Revision))
        .filter(which)
        .exec_with_returning(txn.conn())
        .await
}

/// Why a pitch to this page cannot go on: only while the page is shortlisted and its site is not blocked.
pub(crate) fn refusal(
    page: &prospect::Model,
    settings: Option<&settings::Model>,
) -> Option<String> {
    let blocked = settings.map_or(&[][..], |settings| &settings.blocked_sites);
    let is_shortlisted = page.state == ProspectState::Shortlisted;
    pitch_refusal(is_shortlisted, &page.host, blocked)
}

/// The pitch of a prospect that can still be changed and sent.
pub(crate) async fn open_of(
    txn: &TenantTxn,
    prospect: Uuid,
) -> Result<Option<pitch::Model>, DbErr> {
    pitch::Entity::find()
        .filter(own(txn))
        .filter(pitch::Column::ProspectId.eq(prospect))
        .filter(is_open())
        .one(txn.conn())
        .await
}

/// The open pitch of another page of the same site.
pub(crate) async fn open_beside(
    txn: &TenantTxn,
    row: &prospect::Model,
) -> Result<Option<pitch::Model>, DbErr> {
    pitch::Entity::find()
        .filter(own(txn))
        .filter(pitch::Column::ProspectId.in_subquery(pages_of(txn, row.project_id, &row.host)))
        .filter(pitch::Column::ProspectId.ne(row.id))
        .filter(is_open())
        .one(txn.conn())
        .await
}

/// Tells each of these first pitches when the project last sent another message to its site.
pub(crate) async fn tell_when_written(
    txn: &TenantTxn,
    project: ProjectId,
    shown: &mut [PitchView],
) -> Result<(), DbErr> {
    let firsts = shown.iter().filter(|pitch| is_first(pitch));
    let hosts: BTreeSet<String> = firsts.map(|pitch| pitch.prospect.host.clone()).collect();
    if hosts.is_empty() {
        return Ok(());
    }
    let sent = sent_to(txn, project, hosts).await?;
    for pitch in shown.iter_mut().filter(|pitch| is_first(pitch)) {
        let host = &pitch.prospect.host;
        let last = sent
            .iter()
            .find(|one| one.host == *host && one.id != pitch.id);
        pitch.site_written_at = last.map(|one| one.at);
    }
    Ok(())
}

fn is_first(pitch: &PitchView) -> bool {
    pitch.purpose == PitchPurpose::Pitch
}

/// A message that went to a site.
struct SentTo {
    id: Uuid,
    host: String,
    at: OffsetDateTime,
}

/// What the project sent to these sites, the latest first.
async fn sent_to(
    txn: &TenantTxn,
    project: ProjectId,
    hosts: BTreeSet<String>,
) -> Result<Vec<SentTo>, DbErr> {
    let pages: Vec<(Uuid, String)> = prospect::Entity::find()
        .select_only()
        .column(prospect::Column::Id)
        .column(prospect::Column::Host)
        .filter(prospect::Column::WorkspaceId.eq(txn.scope().workspace().uuid()))
        .filter(prospect::Column::ProjectId.eq(project.uuid()))
        .filter(prospect::Column::Host.is_in(hosts))
        .into_tuple()
        .all(txn.conn())
        .await?;
    let pages: HashMap<Uuid, String> = pages.into_iter().collect();
    let sent: Vec<(Uuid, Uuid, OffsetDateTime)> = pitch::Entity::find()
        .select_only()
        .column(pitch::Column::Id)
        .column(pitch::Column::ProspectId)
        .column(pitch::Column::SentAt)
        .filter(own(txn))
        .filter(pitch::Column::ProspectId.is_in(pages.keys().copied()))
        .filter(pitch::Column::SentAt.is_not_null())
        .order_by_desc(pitch::Column::SentAt)
        .into_tuple()
        .all(txn.conn())
        .await?;
    let sent = sent.into_iter().filter_map(|(id, page, at)| {
        let host = pages.get(&page)?.clone();
        Some(SentTo { id, host, at })
    });
    Ok(sent.collect())
}

/// The ids of the pages of a site among the prospects of a project.
fn pages_of(txn: &TenantTxn, project: Uuid, host: &str) -> SelectStatement {
    prospect::Entity::find()
        .select_only()
        .column(prospect::Column::Id)
        .filter(prospect::Column::WorkspaceId.eq(txn.scope().workspace().uuid()))
        .filter(prospect::Column::ProjectId.eq(project))
        .filter(prospect::Column::Host.eq(host))
        .into_query()
}

/// One page of the pitches, the latest changed first.
pub(crate) async fn list(
    txn: &TenantTxn,
    project: ProjectId,
    which: Which,
    limit: u64,
    offset: u64,
) -> Result<Vec<PitchView>, DbErr> {
    let wanted = of(txn, project)
        .add_option(which.prospect.map(|id| pitch::Column::ProspectId.eq(id)))
        .add_option(which.state.map(|state| pitch::Column::State.eq(state)));
    let rows = pitch::Entity::find()
        .filter(wanted)
        .order_by_desc(pitch::Column::UpdatedAt)
        .order_by_asc(pitch::Column::Id)
        .limit(limit)
        .offset(offset)
        .all(txn.conn())
        .await?;
    let pages = labels(txn, rows.iter().map(|row| row.prospect_id)).await?;
    let shown = rows.into_iter().filter_map(|row| {
        let page = pages.get(&row.prospect_id)?.clone();
        Some(view(row, page))
    });
    let mut shown: Vec<PitchView> = shown.collect();
    tell_when_written(txn, project, &mut shown).await?;
    Ok(shown)
}

/// How many pitches are in each state, of the project or of one prospect.
pub(crate) async fn counts(
    txn: &TenantTxn,
    project: ProjectId,
    prospect: Option<Uuid>,
) -> Result<Counts, DbErr> {
    let of_prospect = prospect.map(|id| pitch::Column::ProspectId.eq(id));
    let states: Vec<(PitchState, i64)> = pitch::Entity::find()
        .select_only()
        .column(pitch::Column::State)
        .column_as(pitch::Column::Id.count(), "pitches")
        .filter(of(txn, project).add_option(of_prospect))
        .group_by(pitch::Column::State)
        .into_tuple()
        .all(txn.conn())
        .await?;
    let mut counts = Counts::default();
    for (state, count) in states {
        let count = u64::try_from(count).unwrap_or_default();
        match state {
            PitchState::Draft => counts.draft = count,
            PitchState::Approved => counts.approved = count,
            PitchState::Sent => counts.sent = count,
            PitchState::Skipped => counts.skipped = count,
        }
    }
    Ok(counts)
}

/// Adds a draft. Nothing when the prospect has an open pitch by now.
pub(crate) async fn add(
    cx: &ModuleContext,
    txn: &TenantTxn,
    project: ProjectId,
    new: NewPitch,
) -> Result<Option<pitch::Model>, DbErr> {
    let now = cx.now();
    let content_hash = new.fields.draft().content_hash();
    let row = pitch::ActiveModel {
        id: Set(cx.ids().next()),
        workspace_id: Set(txn.scope().workspace().uuid()),
        project_id: Set(project.uuid()),
        prospect_id: Set(new.prospect),
        thread_id: Set(new.thread),
        kind: Set(new.fields.kind),
        purpose: Set(new.purpose),
        state: Set(PitchState::Draft),
        recipient: Set(new.fields.recipient),
        recipient_name: Set(new.fields.recipient_name),
        target_url: Set(new.fields.target_url),
        subject: Set(new.fields.subject),
        body: Set(new.fields.body),
        footer: Set(new.fields.footer),
        page_text: Set(new.page_text),
        consent_region: Set(new.consent_region),
        checks: Set(new.checks),
        content_hash: Set(content_hash),
        approved_hash: Set(None),
        approved_at: Set(None),
        revision: Set(1),
        origin: Set(PitchOrigin::Person),
        writing: Set(None),
        sent_at: Set(None),
        sent_via: Set(None),
        sent_note: Set(None),
        skip_reason: Set(None),
        created_at: Set(now),
        updated_at: Set(now),
    };
    let once = OnConflict::new().do_nothing().to_owned();
    let added = pitch::Entity::insert_many([row])
        .on_conflict(once)
        .exec_with_returning(txn.conn())
        .await?;
    Ok(added.into_iter().next())
}

/// Closes a pitch that is held. A write that still waits ends with it.
pub(crate) async fn skip(
    cx: &ModuleContext,
    txn: &TenantTxn,
    held: &pitch::Model,
    reason: &str,
) -> Result<pitch::Model, DbErr> {
    let mut change = pitch::ActiveModel {
        id: Set(held.id),
        state: Set(PitchState::Skipped),
        skip_reason: Set(Some(reason.to_owned())),
        updated_at: Set(cx.now()),
        ..Default::default()
    };
    let dropped = writes::drop_waiting(cx, txn, held, SKIPPED_BEFORE_WRITING).await?;
    if dropped.is_some() {
        change.writing = Set(dropped);
    }
    write(txn, change).await
}

/// Closes the open pitches of prospects that were skipped, by hand, by a block or by the targeting, so none of them can
/// still be sent.
pub(crate) async fn skip_with_prospects(
    cx: &ModuleContext,
    txn: &TenantTxn,
    prospects: Vec<Uuid>,
    reason: &str,
) -> Result<(), DbErr> {
    if prospects.is_empty() {
        return Ok(());
    }
    let theirs = own(txn)
        .add(pitch::Column::ProspectId.is_in(prospects))
        .add(is_open());
    for held in hold_all(txn, theirs).await? {
        skip(cx, txn, &held, reason).await?;
    }
    Ok(())
}
