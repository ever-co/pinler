// SPDX-License-Identifier: Apache-2.0
//! The rules of prospects against what the old ones answered.

use std::cell::Cell;

use ever_pinler_golden_cases::{GoldenError, cases, check};
use ever_pinler_research_data_api::Observation;
use serde::Deserialize;
use serde_json::{Value, json};
use time::OffsetDateTime;
use time::format_description::well_known::Rfc3339;

use super::prospects::{
    Candidate, ExcludedSites, Known, SiteRefusal, answer_title, count_of, gather, imported,
    link_gap_detail, page_language, page_title, ranking_detail, reads_as_list, refused_move,
    shortlist_problem, site_refusal,
};
use super::reasons::{
    Reading, Reason, ReasonKind, add_older_reasons, leaves_you_out, left_out_by_targeting,
    merge_reasons, newer, reading_reasons, targeted_reasons,
};
use crate::settings::left_out;
use crate::tables::kinds::ProspectState;

type Two<T> = (Vec<T>, Vec<T>);

/// A finding of a case, which names only what the rule reads.
fn finding(mut value: Value) -> Observation {
    value["label"] = json!("");
    serde_json::from_value(value).expect("a finding")
}

#[test]
fn reasons_of_a_page_are_kept_once_for_each_standing() -> Result<(), GoldenError> {
    check(
        cases!("mentions/merge-reasons"),
        |(kept, incoming): Two<Reason>| merge_reasons(&kept, &incoming),
    )?;
    check(
        cases!("mentions/add-older-reasons"),
        |(kept, older): Two<Reason>| add_older_reasons(kept, &older),
    )
}

#[test]
fn the_reason_a_page_leaves_the_product_out_follows_its_newest_reading() -> Result<(), GoldenError>
{
    check(
        cases!("mentions/leaves-you-out"),
        |(reading,): (Option<Reading>,)| leaves_you_out(reading.as_ref()),
    )?;
    check(
        cases!("mentions/reading-reasons"),
        |(reasons, reading): (Vec<Reason>, Option<Reading>)| {
            reading_reasons(reasons, reading.as_ref())
        },
    )?;
    check(
        cases!("mentions/newer"),
        |(kept, incoming): (Option<Reading>, Option<Reading>)| newer(kept, incoming),
    )
}

/// A word that names no kind of reason leaves nothing out.
fn kinds_of(words: Vec<String>) -> Vec<ReasonKind> {
    let words = words.into_iter().map(Value::String);
    words
        .filter_map(|word| serde_json::from_value(word).ok())
        .collect()
}

#[test]
fn the_targeting_leaves_out_kinds_of_reasons() -> Result<(), GoldenError> {
    check(
        cases!("mentions/targeting-skip-reasons"),
        |(saved,): (Vec<String>,)| left_out(&saved),
    )?;
    check(
        cases!("mentions/targeted-reasons"),
        |(reasons, skipped): (Vec<Reason>, Vec<String>)| {
            targeted_reasons(reasons, &kinds_of(skipped))
        },
    )?;
    check(
        cases!("mentions/left-out-by-targeting"),
        |(reasons, skipped): (Vec<Reason>, Vec<String>)| {
            left_out_by_targeting(&reasons, &kinds_of(skipped))
        },
    )
}

#[derive(Deserialize)]
struct OldCandidate {
    address: String,
    host: String,
    title: Option<String>,
    reasons: Vec<Reason>,
    reading: Option<Reading>,
}

#[test]
fn a_known_prospect_gains_what_a_candidate_brings() -> Result<(), GoldenError> {
    check(
        cases!("mentions/merged-prospect"),
        |(known, old): (Known, OldCandidate)| {
            let candidate = Candidate {
                address: old.address,
                host: old.host,
                title: old.title,
                reasons: old.reasons,
                reading: old.reading,
            };
            let merged = known.with(&candidate);
            json!({ "changed": merged != known, "values": merged })
        },
    )
}

#[test]
fn a_title_reads_as_a_list_when_it_ranks_compares_or_names_alternatives() -> Result<(), GoldenError>
{
    check(
        cases!("mentions/reads-as-list"),
        |(title,): (Option<String>,)| reads_as_list(title.as_deref().unwrap_or_default()),
    )
}

#[test]
fn a_page_says_its_title_and_its_language() -> Result<(), GoldenError> {
    check(cases!("mentions/page-title"), |(source,): (String,)| {
        page_title(&source)
    })?;
    check(cases!("mentions/page-language"), |(source,): (String,)| {
        page_language(&source)
    })?;
    check(
        cases!("mentions/answer-title"),
        |(title, host): (Option<String>, String)| answer_title(title.as_deref(), &host),
    )
}

#[test]
fn a_reason_says_what_the_run_found() -> Result<(), GoldenError> {
    check(
        cases!("mentions/count-of"),
        |(count, one, many): (u64, String, String)| count_of(count, &one, &many),
    )?;
    check(
        cases!("mentions/link-gap-detail"),
        |(found, competitor): (Value, Option<String>)| {
            link_gap_detail(&finding(found), competitor.as_deref())
        },
    )?;
    check(
        cases!("mentions/ranking-detail"),
        |(found, keyword): (Value, Option<String>)| {
            ranking_detail(&finding(found), keyword.as_deref())
        },
    )
}

#[test]
fn a_blocked_an_own_and_a_competing_site_are_no_prospects() -> Result<(), GoldenError> {
    check(
        cases!("mentions/site-refusal"),
        |(host, blocked, excluded): (String, Vec<String>, ExcludedSites)| {
            site_refusal(&host, &blocked, &excluded)
        },
    )?;
    check(
        cases!("mentions/refused-move"),
        |(refusal, state): (SiteRefusal, ProspectState)| refused_move(&refusal, state),
    )
}

#[test]
fn a_page_is_shortlisted_only_from_a_recent_reading() -> Result<(), GoldenError> {
    check(
        cases!("mentions/shortlist-problem"),
        |(reading, languages, now): (Option<Value>, Vec<String>, String)| {
            let now = OffsetDateTime::parse(&now, &Rfc3339).expect("a moment");
            // The old server did not count the days of a reading with no moment. No reading is stored without one now.
            let has_no_moment = |old: &Value| old["checkedAt"] == "not a date";
            if reading.as_ref().is_some_and(has_no_moment) {
                return None;
            }
            let read = |old| serde_json::from_value::<Reading>(old).expect("a reading");
            shortlist_problem(reading.map(read).as_ref(), &languages, now)
        },
    )
}

fn a_candidate(count: usize) -> Candidate {
    Candidate {
        address: format!("https://lists.example.net/{count}"),
        host: "lists.example.net".to_owned(),
        title: None,
        reasons: vec![Reason {
            kind: ReasonKind::Imported,
            detail: "Added by hand".to_owned(),
            run_id: None,
            observation: None,
            subject: None,
        }],
        reading: None,
    }
}

#[test]
fn a_search_looks_at_a_thousand_pages() {
    let nobody = ExcludedSites::default();
    let taken = Cell::new(0);
    let all = (0..1_200).map(|count| {
        taken.set(count + 1);
        a_candidate(count % 1_100)
    });
    let gathered = gather(all, &[], &[], &nobody);
    assert_eq!((gathered.len(), taken.get()), (1_000, 1_200));
    let left = gather([a_candidate(1)], &[ReasonKind::Imported], &[], &nobody);
    assert_eq!(left, []);
}

#[test]
fn one_line_pasted_twice_is_one_page() {
    let lines = [
        "lists.example.net/top",
        "https://www.example.org",
        "  ",
        "https://lists.example.net/top#best",
    ];
    let lines = lines.map(str::to_owned).to_vec();
    let nobody = ExcludedSites::default();
    let (candidates, refused) = imported(lines, Some("  "), &[], &nobody);
    let found = candidates.iter();
    let found = found.map(|one| (one.address.as_str(), one.reasons[0].detail.as_str()));
    let expected = [
        ("https://lists.example.net/top", "Added by hand"),
        ("https://www.example.org/", "Added by hand"),
    ];
    assert_eq!(found.collect::<Vec<_>>(), expected);
    let refused = refused.iter();
    let refused = refused.map(|one| (one.line.as_str(), one.reason.as_str()));
    assert_eq!(refused.collect::<Vec<_>>(), [("  ", "Not a web address.")]);
}
