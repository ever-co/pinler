// SPDX-License-Identifier: Apache-2.0
//! The sites answers cited, and what runs of `backlinks` and `domain` read of sites.

use std::cmp::Reverse;
use std::collections::{BTreeMap, HashMap, HashSet};

use ever_pinler_db::{DbErr, TenantTxn};
use ever_pinler_research_data_api::{
    CITATION_WINDOW_DAYS, CitedSite, RunId, SiteReading, SiteReadings, SiteReadingsAsked,
};
use sea_orm::{
    ColumnTrait as _, EntityTrait as _, QueryFilter as _, QueryOrder as _, QuerySelect as _,
    QueryTrait as _,
};
use serde_json::{Number, Value};
use time::{Duration, OffsetDateTime};
use url::Url;
use uuid::Uuid;

use crate::figures::first_answers;
use crate::figures::written::is_text;
use crate::tables::run::{self, Status};
use crate::tables::{answer, answer_source};

/// The operation that reads the referring domains of a site.
const BACKLINKS: &str = "backlinks";
/// The operation that reads the monthly visits of a site.
const DOMAIN: &str = "domain";
/// How many runs give their findings at a time.
const BATCH: usize = 50;

fn without_www(host: &str) -> &str {
    host.strip_prefix("www.").unwrap_or(host)
}

/// The sites the answers of the last days cited, the most cited first.
pub(super) async fn cited(
    txn: &TenantTxn,
    project: Uuid,
    now: OffsetDateTime,
) -> Result<Vec<CitedSite>, DbErr> {
    use answer_source::Column as S;
    let since = now - Duration::days(i64::from(CITATION_WINDOW_DAYS));
    let answers = first_answers(txn, project)
        .filter(answer::Column::MeasuredAt.between(since, now))
        .select_only()
        .column(answer::Column::Id);
    let rows: Vec<(String, i64)> = answer_source::Entity::find()
        .select_only()
        .column(S::Host)
        .column_as(S::Id.count(), "count")
        .filter(S::WorkspaceId.eq(txn.scope().workspace().uuid()))
        .filter(S::AnswerId.in_subquery(answers.into_query()))
        .group_by(S::Host)
        .into_tuple()
        .all(txn.conn())
        .await?;
    let mut sites: BTreeMap<String, u64> = BTreeMap::new();
    for (host, count) in rows {
        let site = without_www(&host).to_owned();
        *sites.entry(site).or_default() += u64::try_from(count).unwrap_or_default();
    }
    let sites = sites.into_iter();
    let mut sites: Vec<CitedSite> = sites
        .map(|(site, citations)| CitedSite { site, citations })
        .collect();
    sites.sort_by_key(|site| Reverse(site.citations));
    Ok(sites)
}

/// A run that read a site, without its findings.
type Reader = (Uuid, String, Value, OffsetDateTime);

/// The newest readings of the sites asked, in the order asked.
pub(super) async fn readings(
    txn: &TenantTxn,
    asked: &SiteReadingsAsked,
) -> Result<Vec<SiteReadings>, DbErr> {
    let sites: HashSet<&str> = asked.sites.iter().map(String::as_str).collect();
    if sites.is_empty() {
        return Ok(Vec::new());
    }
    let mut found: HashMap<String, SiteReadings> = HashMap::new();
    let readers = newest_readers(txn, asked).await?.into_iter();
    let readers: Vec<(String, Reader)> = readers
        .filter_map(|reader| Some((site_of(&reader.2, asked.own_site.as_deref())?, reader)))
        .filter(|(site, _)| sites.contains(site.as_str()))
        .collect();
    for batch in readers.chunks(BATCH) {
        let ids = batch.iter().map(|(_, reader)| reader.0);
        let mut findings = findings_of(txn, ids.collect()).await?;
        for (site, (id, capability, _, stored)) in batch {
            let value = findings.remove(id);
            let value = value.and_then(|findings| value_of(capability, &findings));
            let Some(value) = value else {
                continue;
            };
            let entry = found.entry(site.clone()).or_insert_with(|| SiteReadings {
                site: site.clone(),
                referring_domains: None,
                monthly_visits: None,
            });
            let metric = if capability == BACKLINKS {
                &mut entry.referring_domains
            } else {
                &mut entry.monthly_visits
            };
            metric.get_or_insert(SiteReading {
                value,
                read_at: stored.to_offset(time::UtcOffset::UTC).date(),
                run: RunId(*id),
            });
        }
    }
    let asked = asked.sites.iter();
    Ok(asked.filter_map(|site| found.remove(site)).collect())
}

/// The newest run of each operation and target as it was typed, the newest first.
async fn newest_readers(txn: &TenantTxn, asked: &SiteReadingsAsked) -> Result<Vec<Reader>, DbErr> {
    use run::Column as R;
    let mut runs = run::Entity::find()
        .select_only()
        .columns([R::Id, R::Capability, R::Input, R::CreatedAt])
        .filter(R::WorkspaceId.eq(txn.scope().workspace().uuid()))
        .filter(R::ProjectId.eq(asked.project.0))
        .filter(R::Status.eq(Status::Completed))
        .filter(R::Capability.is_in([BACKLINKS, DOMAIN]));
    if let Some(until) = asked.until {
        runs = runs.filter(R::CreatedAt.lte(until));
    }
    let runs: Vec<Reader> = runs
        .order_by_desc(R::CreatedAt)
        .order_by_desc(R::Id)
        .into_tuple()
        .all(txn.conn())
        .await?;
    let mut seen = HashSet::new();
    let newest = runs.into_iter().filter(|(_, capability, input, _)| {
        let target = input.get("target").filter(|target| !target.is_null());
        let target = target.map(|target| match target {
            Value::String(text) => text.to_lowercase(),
            other => other.to_string(),
        });
        seen.insert((capability.clone(), target))
    });
    Ok(newest.collect())
}

/// The site a run read: the host of its target, or the site of the project for a run without one.
fn site_of(input: &Value, own_site: Option<&str>) -> Option<String> {
    let target = input.get("target").and_then(Value::as_str);
    let target = target.map_or_default(str::trim);
    if target.is_empty() {
        return own_site.map(str::to_owned);
    }
    let address = if target.contains("://") {
        target.to_owned()
    } else {
        format!("https://{target}")
    };
    let address = Url::parse(&address).ok()?;
    let host = address.host_str()?.to_lowercase();
    Some(without_www(&host).to_owned())
}

async fn findings_of(txn: &TenantTxn, runs: Vec<Uuid>) -> Result<HashMap<Uuid, Value>, DbErr> {
    use run::Column as R;
    let rows: Vec<(Uuid, Value)> = run::Entity::find()
        .select_only()
        .columns([R::Id, R::Observations])
        .filter(R::WorkspaceId.eq(txn.scope().workspace().uuid()))
        .filter(R::Id.is_in(runs))
        .into_tuple()
        .all(txn.conn())
        .await?;
    Ok(rows.into_iter().collect())
}

/// The number of the first finding that holds what an operation reads.
fn value_of(capability: &str, findings: &Value) -> Option<Number> {
    let holds = |finding: &&Value| {
        let kind = finding.get("kind");
        if capability == BACKLINKS {
            let metric = finding
                .get("details")
                .and_then(|details| details.get("metric"));
            return is_text(kind, "link-metric") && is_text(metric, "referring_domains");
        }
        is_text(kind, "domain-metric") && is_text(finding.get("label"), "etv")
    };
    let finding = findings.as_array()?.iter().find(holds)?;
    finding.get("value")?.as_number().cloned()
}
