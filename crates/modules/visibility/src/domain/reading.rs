// SPDX-License-Identifier: Apache-2.0
//! What reading one answer does for each company the project tracks. `answer-text` finds the places a name or a domain
//! stands and cuts a passage around each. A company without a find is not named. The judge rules on the companies with
//! candidates, except those whose verdict still holds: the same judge, the same names since the verdict, and the same
//! finds. A company the judge could not rule on stays unjudged until the answer is read again.

use std::collections::BTreeMap;

use ever_pinler_answer_text::passages::{Span, Tracked, candidates};
use ever_pinler_visibility_judge_api::{
    Candidate, JudgeRequest, Judged, JudgedCompany, MentionState as Ruled, Tone as Toned,
};
use time::OffsetDateTime;
use uuid::Uuid;

use crate::tables::judged::verdict;
use crate::tables::kinds::{MentionState, Tone};

/// A company as the answers are read for it.
#[derive(Debug, Clone)]
pub(crate) struct Company {
    pub(crate) id: Uuid,
    /// Its name first, then its other names.
    pub(crate) names: Vec<String>,
    pub(crate) domains: Vec<String>,
    pub(crate) description: String,
    /// When its names last changed.
    pub(crate) changed_at: OffsetDateTime,
}

/// A verdict as it is kept.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Row {
    pub(crate) company: Uuid,
    pub(crate) state: MentionState,
    pub(crate) recommended: bool,
    pub(crate) tone: Option<Tone>,
    pub(crate) mention_confidence: Option<f64>,
    pub(crate) tone_confidence: Option<f64>,
    /// The passage behind it, in characters of the stored answer.
    pub(crate) passage: Option<Span>,
    /// Where the company is first named, in characters of the stored answer.
    pub(crate) first_offset: Option<usize>,
    pub(crate) mention_count: usize,
    /// Its place among the companies the answer names, from 1.
    pub(crate) position: Option<usize>,
    pub(crate) judge_version: String,
}

/// Where a company stands in an answer.
#[derive(Debug)]
struct Found {
    first: Option<usize>,
    count: usize,
    /// Each candidate sent to the judge, by its number.
    passages: BTreeMap<u32, Span>,
}

/// One answer as it is read.
#[derive(Debug)]
pub(crate) struct Reading {
    /// What the judge is asked: the companies with candidates whose verdict must be given again.
    pub(crate) request: JudgeRequest,
    /// The companies in the order of the project, with their finds.
    found: Vec<(Uuid, Found)>,
    /// The verdicts that still hold.
    kept: BTreeMap<Uuid, verdict::Model>,
    /// The version the verdicts are given by.
    version: String,
}

/// A place as a number the judge reads.
fn place(at: usize) -> u32 {
    u32::try_from(at).unwrap_or(u32::MAX)
}

/// A count as the table keeps it.
fn whole(count: usize) -> i32 {
    i32::try_from(count).unwrap_or(i32::MAX)
}

/// When a verdict an answer has still holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Holds {
    /// With the same judge, a company unchanged since, and the same finds.
    Unchanged,
    /// Only domains changed hands, and no model is asked for that: what was ruled stays while the company is still found.
    /// A name that was ruled to mean something else counts once a domain of the company stands beside it.
    WhileFound,
}

/// Whether a verdict still holds for a company found again.
fn holds(
    before: &verdict::Model,
    company: &Company,
    found: &Found,
    version: &str,
    when: Holds,
) -> bool {
    let same_finds =
        before.first_offset == found.first.map(whole) && before.mention_count == whole(found.count);
    let still = match when {
        Holds::Unchanged => {
            same_finds && before.judge_version == version && before.updated_at >= company.changed_at
        }
        Holds::WhileFound => same_finds || (before.state == MentionState::Named && found.count > 0),
    };
    still && before.state != MentionState::Unjudged
}

/// Reads an answer for the companies of the project, beside the verdicts it has, for the judge of this version.
pub(crate) fn reading(
    text: &str,
    language: &str,
    companies: &[Company],
    before: &[verdict::Model],
    version: &str,
    when: Holds,
) -> Reading {
    let tracked: Vec<Tracked<'_>> = companies
        .iter()
        .map(|company| Tracked {
            names: &company.names,
            domains: &company.domains,
        })
        .collect();
    let mut number = 0;
    let mut asked = Vec::new();
    let mut found = Vec::new();
    let mut kept = BTreeMap::new();
    for (company, held) in companies.iter().zip(candidates(text, &tracked)) {
        let mut here = Found {
            first: held.finds.first().map(|span| span.start),
            count: held.finds.len(),
            passages: BTreeMap::new(),
        };
        let prior = before.iter().find(|one| one.company_id == company.id);
        if let Some(prior) = prior.filter(|prior| holds(prior, company, &here, version, when)) {
            kept.insert(company.id, prior.clone());
        } else if !held.passages.is_empty() {
            let mut listed = Vec::new();
            for passage in held.passages {
                number += 1;
                here.passages.insert(number, passage.span);
                listed.push(Candidate {
                    number,
                    start: place(passage.span.start),
                    end: place(passage.span.end),
                    text: passage.text,
                });
            }
            asked.push(JudgedCompany {
                id: company.id.to_string(),
                names: company.names.clone(),
                domains: company.domains.clone(),
                description: company.description.clone(),
                candidates: listed,
            });
        }
        found.push((company.id, here));
    }
    Reading {
        request: JudgeRequest {
            answer: text.to_owned(),
            language: Some(language.to_owned()),
            companies: asked,
        },
        found,
        kept,
        version: version.to_owned(),
    }
}

const fn state(ruled: Ruled) -> MentionState {
    match ruled {
        Ruled::Named => MentionState::Named,
        Ruled::OtherMeaning => MentionState::OtherMeaning,
        Ruled::OtherCompany => MentionState::OtherCompany,
        Ruled::KnowsNothing => MentionState::KnowsNothing,
    }
}

const fn tone(toned: Toned) -> Tone {
    match toned {
        Toned::Positive => Tone::Positive,
        Toned::Neutral => Tone::Neutral,
        Toned::Mixed => Tone::Mixed,
        Toned::Negative => Tone::Negative,
    }
}

/// A verdict that still holds, where the company stands now.
fn kept_row(kept: &verdict::Model, found: &Found) -> Row {
    let passage = kept
        .passage_start
        .zip(kept.passage_end)
        .map(|(start, end)| Span {
            start: usize::try_from(start).unwrap_or(0),
            end: usize::try_from(end).unwrap_or(0),
        });
    Row {
        company: kept.company_id,
        state: kept.state,
        recommended: kept.recommended,
        tone: kept.tone,
        mention_confidence: kept.mention_confidence,
        tone_confidence: kept.tone_confidence,
        passage,
        first_offset: found.first,
        mention_count: found.count,
        position: None,
        judge_version: kept.judge_version.clone(),
    }
}

impl Reading {
    /// The verdicts of every company of the project, with the rulings of the judge on those it was asked about.
    pub(crate) fn rows(&self, judged: &Judged) -> Vec<Row> {
        let mut rows: Vec<Row> = self
            .found
            .iter()
            .map(|(company, found)| self.row(*company, found, judged))
            .collect();
        let mut named: Vec<&mut Row> = rows
            .iter_mut()
            .filter(|row| row.state == MentionState::Named)
            .collect();
        named.sort_by_key(|row| row.first_offset);
        for (place, row) in named.into_iter().enumerate() {
            row.position = Some(place + 1);
        }
        rows
    }

    /// Whether the judge left a company of the answer unjudged.
    pub(crate) fn left_unjudged(rows: &[Row]) -> bool {
        rows.iter().any(|row| row.state == MentionState::Unjudged)
    }

    fn row(&self, company: Uuid, found: &Found, judged: &Judged) -> Row {
        if let Some(kept) = self.kept.get(&company) {
            return kept_row(kept, found);
        }
        let blank = Row {
            company,
            state: MentionState::NotNamed,
            recommended: false,
            tone: None,
            mention_confidence: None,
            tone_confidence: None,
            passage: None,
            first_offset: found.first,
            mention_count: found.count,
            position: None,
            judge_version: self.version.clone(),
        };
        if found.passages.is_empty() {
            return blank;
        }
        let id = company.to_string();
        let Some(verdict) = judged.verdicts.iter().find(|one| one.company == id) else {
            return Row {
                state: MentionState::Unjudged,
                ..blank
            };
        };
        Row {
            state: state(verdict.state),
            recommended: verdict.recommended,
            tone: verdict.tone.map(tone),
            mention_confidence: Some(verdict.state_confidence),
            tone_confidence: verdict.tone_confidence,
            passage: found.passages.get(&verdict.passage).copied(),
            judge_version: judged.version.clone(),
            ..blank
        }
    }
}

#[cfg(test)]
mod tests {
    use ever_pinler_judge_model::{NAMES_VERSION, by_name_only};
    use ever_pinler_test_utils::TEST_NOW;

    use super::*;

    fn company(id: u128, names: &[&str], domains: &[&str]) -> Company {
        Company {
            id: Uuid::from_u128(id),
            names: names.iter().map(|one| (*one).to_owned()).collect(),
            domains: domains.iter().map(|one| (*one).to_owned()).collect(),
            description: String::new(),
            changed_at: TEST_NOW,
        }
    }

    fn salons() -> Vec<Company> {
        vec![
            company(1, &["Acme Booking", "Acme"], &["acme.test"]),
            company(2, &["Birch Schedule"], &[]),
            company(3, &["Cedar Desk"], &[]),
        ]
    }

    const ANSWER: &str = "Birch Schedule is cheap. **Acme Booking** takes deposits; see acme.test.";

    fn read_by_names(before: &[verdict::Model]) -> (Reading, Vec<Row>) {
        let reading = reading(
            ANSWER,
            "en",
            &salons(),
            before,
            NAMES_VERSION,
            Holds::Unchanged,
        );
        let judged = by_name_only(&reading.request);
        let rows = reading.rows(&judged);
        (reading, rows)
    }

    fn kept(row: &Row, answer: Uuid) -> verdict::Model {
        verdict::Model {
            id: Uuid::from_u128(99),
            workspace_id: Uuid::from_u128(98),
            project_id: Uuid::from_u128(97),
            answer_id: answer,
            company_id: row.company,
            state: row.state,
            recommended: row.recommended,
            tone: row.tone,
            mention_confidence: row.mention_confidence,
            tone_confidence: row.tone_confidence,
            passage_start: row.passage.map(|span| whole(span.start)),
            passage_end: row.passage.map(|span| whole(span.end)),
            first_offset: row.first_offset.map(whole),
            mention_count: whole(row.mention_count),
            position: row.position.map(whole),
            judge_version: row.judge_version.clone(),
            subject_key: None,
            created_at: TEST_NOW,
            updated_at: TEST_NOW,
        }
    }

    #[test]
    fn every_company_gets_a_row_with_its_finds_passage_and_place() {
        let (reading, rows) = read_by_names(&[]);
        let asked: Vec<&str> = reading
            .request
            .companies
            .iter()
            .map(|one| one.id.as_str())
            .collect();
        assert_eq!(
            asked,
            [
                Uuid::from_u128(1).to_string(),
                Uuid::from_u128(2).to_string()
            ]
        );
        let states: Vec<MentionState> = rows.iter().map(|row| row.state).collect();
        assert_eq!(
            states,
            [
                MentionState::Named,
                MentionState::Named,
                MentionState::NotNamed
            ]
        );
        let acme = &rows[0];
        let at = |text: &str| ANSWER.find(text).map(|byte| ANSWER[..byte].chars().count());
        assert_eq!(acme.first_offset, at("Acme Booking"));
        assert_eq!(acme.mention_count, 2, "the name and the domain");
        let passage = acme.passage.expect("a passage");
        let stored: String = ANSWER
            .chars()
            .skip(passage.start)
            .take(passage.end - passage.start)
            .collect();
        assert_eq!(stored, "Acme Booking** takes deposits; see acme.test.");
        let places: Vec<Option<usize>> = rows.iter().map(|row| row.position).collect();
        assert_eq!(places, [Some(2), Some(1), None], "Birch comes first");
        assert_eq!(rows[2].judge_version, NAMES_VERSION);
        assert_eq!(rows[2].mention_count, 0);
    }

    #[test]
    fn a_verdict_that_holds_is_not_asked_again() {
        let (_, rows) = read_by_names(&[]);
        let answer = Uuid::from_u128(50);
        let before: Vec<verdict::Model> = rows.iter().map(|row| kept(row, answer)).collect();
        let (again, kept_rows) = read_by_names(&before);
        assert_eq!(
            again.request.companies.len(),
            0,
            "the same judge, companies and finds"
        );
        assert_eq!(kept_rows, rows);

        let mut renamed = salons();
        renamed[1].changed_at = TEST_NOW + time::Duration::minutes(1);
        let changed = reading(
            ANSWER,
            "en",
            &renamed,
            &before,
            NAMES_VERSION,
            Holds::Unchanged,
        );
        let asked: Vec<&str> = changed
            .request
            .companies
            .iter()
            .map(|one| one.id.as_str())
            .collect();
        assert_eq!(
            asked,
            [Uuid::from_u128(2).to_string()],
            "only the company that changed"
        );

        let other = reading(
            ANSWER,
            "en",
            &salons(),
            &before,
            "model-1",
            Holds::Unchanged,
        );
        assert_eq!(
            other.request.companies.len(),
            2,
            "a new judge rules on all again"
        );
    }

    #[test]
    fn a_domain_that_changed_hands_keeps_what_the_judge_ruled() {
        let text = "Birch Schedule is cheap. **Acme Booking** takes deposits; see salon-desk.test.";
        let read = |acme: &[&str], birch: &[&str], before: &[verdict::Model]| {
            let mut companies = salons();
            companies[0].domains = acme.iter().map(|one| (*one).to_owned()).collect();
            companies[1].domains = birch.iter().map(|one| (*one).to_owned()).collect();
            let when = Holds::WhileFound;
            let reading = reading(text, "en", &companies, before, "model-1", when);
            reading.rows(&by_name_only(&reading.request))
        };
        let mut rows = read(&["salon-desk.test"], &[], &[]);
        assert_eq!(rows[0].mention_count, 2, "the name and the domain");
        rows[0].tone = Some(Tone::Positive);
        rows[1].state = MentionState::OtherMeaning;
        for row in &mut rows {
            row.judge_version = "model-1".to_owned();
        }
        let answer = Uuid::from_u128(50);
        let before: Vec<verdict::Model> = rows.iter().map(|row| kept(row, answer)).collect();
        let lost = read(&[], &[], &before);
        assert_eq!(
            (lost[0].state, lost[0].tone, lost[0].mention_count),
            (MentionState::Named, Some(Tone::Positive), 1),
            "its name is still there"
        );
        assert_eq!(lost[1].state, MentionState::OtherMeaning);
        let moved = read(&[], &["salon-desk.test"], &before);
        assert_eq!(
            (moved[1].state, moved[1].judge_version.as_str()),
            (MentionState::Named, NAMES_VERSION),
            "a domain means nobody else"
        );
    }

    #[test]
    fn a_company_the_judge_left_unjudged_waits_and_is_asked_again() {
        let reading = reading(ANSWER, "en", &salons(), &[], "model-1", Holds::Unchanged);
        let mut judged = by_name_only(&reading.request);
        judged.version = "model-1".to_owned();
        let birch = judged.verdicts.remove(1);
        judged.unjudged.push(birch.company);
        let rows = reading.rows(&judged);
        assert_eq!(rows[1].state, MentionState::Unjudged);
        assert_eq!(rows[1].passage, None);
        assert!(Reading::left_unjudged(&rows));
        let answer = Uuid::from_u128(50);
        let before: Vec<verdict::Model> = rows.iter().map(|row| kept(row, answer)).collect();
        let again = super::reading(
            ANSWER,
            "en",
            &salons(),
            &before,
            "model-1",
            Holds::Unchanged,
        );
        let asked: Vec<&str> = again
            .request
            .companies
            .iter()
            .map(|one| one.id.as_str())
            .collect();
        assert_eq!(asked, [Uuid::from_u128(2).to_string()]);
    }
}
