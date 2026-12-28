// SPDX-License-Identifier: Apache-2.0
//! The positions a run found for its keywords, one row each. A keyword that was not found says how far the supplier
//! looked, because "not in the first ten" and "no results at all" are different answers.

use ever_pinler_stable_json::sha256;
use serde_json::{Value, json};
use time::OffsetDateTime;

use super::written::{DATAFORSEO, captured, filled, is_text, text_of, whole};
use crate::tables::rank_point::Standing;
use crate::tables::run;

/// The lowest position a search page can hold.
const LOWEST: i64 = 2_147_483_647;

/// A keyword a run looked for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct RankPoint {
    /// Its place among the findings of the run.
    pub(crate) position: i32,
    pub(crate) keyword: String,
    /// The same for every reading of one capture.
    pub(crate) capture_key: String,
    /// The position in the results, from 1.
    pub(crate) rank: Option<i32>,
    pub(crate) standing: Standing,
    /// How many results the supplier returned.
    pub(crate) returned: Option<i64>,
    /// When the supplier says it was captured.
    pub(crate) captured_at: Option<OffsetDateTime>,
}

/// The rank findings of a run, in the order it found them.
pub(crate) fn ranks_of(run: &run::Model) -> Vec<RankPoint> {
    let findings = run.observations.as_array().map_or(&[][..], Vec::as_slice);
    let mut points: Vec<RankPoint> = Vec::new();
    for (position, finding) in findings.iter().enumerate() {
        if !is_text(finding.get("kind"), "rank") {
            continue;
        }
        let keyword = text_of(finding.get("label"))
            .unwrap_or_default()
            .into_owned();
        let earlier = points
            .iter()
            .filter(|point| point.keyword == keyword)
            .count();
        let details = finding.get("details").unwrap_or(&Value::Null);
        let receipt = receipt_of(run, details);
        let rank = rank_of(finding);
        let returned = whole(details.get("returned"));
        points.push(RankPoint {
            position: i32::try_from(position).unwrap_or(i32::MAX),
            capture_key: sha256(&json!([
                run.provider_id,
                run.series,
                keyword,
                receipt,
                earlier
            ])),
            keyword,
            rank,
            standing: standing(rank, details, returned),
            returned,
            captured_at: captured_at(run, details),
        });
    }
    points
}

fn rank_of(finding: &Value) -> Option<i32> {
    let rank = whole(finding.get("value")).filter(|rank| (1..=LOWEST).contains(rank));
    rank.and_then(|rank| i32::try_from(rank).ok())
}

/// The receipt of the supplier, which every reading of one capture shares. Without one it belongs to its run alone.
fn receipt_of(run: &run::Model, details: &Value) -> String {
    if let Some(search) = filled(details.get("supplierSearchId")) {
        return format!("search:{search}");
    }
    let task = filled(details.get("taskId")).filter(|_| run.provider_id == DATAFORSEO);
    match task {
        Some(task) => format!("task:{task}"),
        None => format!("run:{}", run.id),
    }
}

fn captured_at(run: &run::Model, details: &Value) -> Option<OffsetDateTime> {
    let of_supplier = || {
        let written = details
            .get("datetime")
            .filter(|_| run.provider_id == DATAFORSEO);
        text_of(written)
    };
    let written = text_of(details.get("observedAt")).or_else(of_supplier)?;
    captured(&run.provider_id, &written)
}

fn standing(rank: Option<i32>, details: &Value, returned: Option<i64>) -> Standing {
    if rank.is_some() {
        return Standing::Ranked;
    }
    match (text_of(details.get("state")).as_deref(), returned) {
        (Some("found"), _) => Standing::FoundWithoutPosition,
        (Some("not in returned results"), Some(1..)) => Standing::OutsideObserved,
        (Some("empty result list"), Some(0)) => Standing::EmptyResults,
        (Some("partial result list"), _) => Standing::PartialResults,
        _ => Standing::Unknown,
    }
}
