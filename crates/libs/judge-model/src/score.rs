// SPDX-License-Identifier: Apache-2.0
//! The report of a judge on the held-out part of the labelled set, against the targets of the plan.

use std::collections::BTreeMap;

use ever_pinler_visibility_judge_api::{JudgeRequest, Judged, MentionState, Tone, Verdict};
use serde::{Deserialize, Serialize};

use crate::set::{Case, Label, LabelState, Part, Set};

/// The digits a share keeps.
const SHARE_DIGITS: f64 = 10_000.0;

/// How one figure is held to its target.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Bound {
    /// The share is at least the target.
    AtLeast,
    /// The share is at most the target.
    AtMost,
}

/// The figures of a report, with their targets, in the order a page shows them.
const TARGETS: [(&str, f64, Bound); 8] = [
    ("stateAccuracy", 0.97, Bound::AtLeast),
    ("mentionsFound", 0.98, Bound::AtLeast),
    ("falseMentions", 0.02, Bound::AtMost),
    ("recommendedF1", 0.90, Bound::AtLeast),
    ("toneExact", 0.85, Bound::AtLeast),
    ("oppositeTones", 0.02, Bound::AtMost),
    ("passageHolds", 0.95, Bound::AtLeast),
    ("worstLanguage", 0.93, Bound::AtLeast),
];

/// A count of rulings among some labels.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Tally {
    /// The labels counted in: the right rulings, or for a figure held to a ceiling the wrong ones.
    pub right: usize,
    /// The labels it is taken from.
    pub total: usize,
}

impl Tally {
    fn add(&mut self, right: bool) {
        self.total += 1;
        if right {
            self.right += 1;
        }
    }

    /// The share, rounded to four places; nothing to count is the best share of its bound.
    fn share(self, bound: Bound) -> f64 {
        if self.total == 0 {
            return match bound {
                Bound::AtLeast => 1.0,
                Bound::AtMost => 0.0,
            };
        }
        let share = count(self.right) / count(self.total);
        (share * SHARE_DIGITS).round() / SHARE_DIGITS
    }
}

/// A count as a float; the counts of a set are far below where a float loses a unit.
#[expect(
    clippy::cast_precision_loss,
    reason = "a set holds a few hundred labels"
)]
fn count(number: usize) -> f64 {
    number as f64
}

/// One figure against its target.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Figure {
    /// Its key, such as `stateAccuracy`.
    pub name: String,
    /// What it counts: the right rulings, or for a figure held to a ceiling the wrong ones.
    pub count: usize,
    /// The labels it counts among.
    pub total: usize,
    /// The share.
    pub value: f64,
    /// The target.
    pub target: f64,
    /// How the share is held to the target.
    pub bound: Bound,
    /// Whether the share meets the target.
    pub met: bool,
}

/// The report of one judge version on one set version.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Report {
    /// The version of the judge.
    pub judge_version: String,
    /// The version of the set.
    pub set_version: String,
    /// Whether the judge reads names only.
    pub by_name_only: bool,
    /// The held-out answers read.
    pub answers: usize,
    /// Their labels.
    pub labels: usize,
    /// The figures of the plan, each against its target.
    pub figures: Vec<Figure>,
    /// The right states, by the state of the label.
    pub states: BTreeMap<String, Tally>,
    /// The right states, by language.
    pub languages: BTreeMap<String, Tally>,
    /// Whether every figure meets its target.
    pub met: bool,
}

/// What a judge made of one labelled company.
enum Ruled<'a> {
    /// The answer has no candidate of it, so it was not asked.
    NotNamed,
    /// It was asked and left without a verdict.
    Unjudged,
    /// Its verdict.
    Verdict(&'a Verdict),
}

impl Ruled<'_> {
    fn of<'a>(label: &Label, request: &JudgeRequest, judged: Option<&'a Judged>) -> Ruled<'a> {
        let asked = request
            .companies
            .iter()
            .any(|company| company.id == label.company);
        if !asked {
            return Ruled::NotNamed;
        }
        let verdict = judged.and_then(|judged| {
            judged
                .verdicts
                .iter()
                .find(|verdict| verdict.company == label.company)
        });
        verdict.map_or(Ruled::Unjudged, Ruled::Verdict)
    }

    fn state(&self) -> Option<LabelState> {
        match self {
            Ruled::NotNamed => Some(LabelState::NotNamed),
            Ruled::Unjudged => None,
            Ruled::Verdict(verdict) => Some(match verdict.state {
                MentionState::Named => LabelState::Named,
                MentionState::OtherMeaning => LabelState::OtherMeaning,
                MentionState::OtherCompany => LabelState::OtherCompany,
                MentionState::KnowsNothing => LabelState::KnowsNothing,
            }),
        }
    }

    fn named(&self) -> bool {
        self.state() == Some(LabelState::Named)
    }

    fn recommended(&self) -> bool {
        matches!(self, Ruled::Verdict(verdict) if verdict.recommended)
    }

    fn tone(&self) -> Option<Tone> {
        match self {
            Ruled::Verdict(verdict) => verdict.tone,
            Ruled::NotNamed | Ruled::Unjudged => None,
        }
    }

    /// The text of the passage the verdict points at.
    fn passage<'a>(&self, request: &'a JudgeRequest) -> Option<&'a str> {
        let Ruled::Verdict(verdict) = self else {
            return None;
        };
        let candidates = request
            .companies
            .iter()
            .flat_map(|company| company.candidates.iter());
        candidates
            .filter(|candidate| candidate.number == verdict.passage)
            .map(|candidate| candidate.text.as_str())
            .next()
    }
}

/// The counts behind the figures.
#[derive(Default)]
struct Counts {
    states: Tally,
    mentions: Tally,
    false_mentions: Tally,
    recommended: Tally,
    tone: Tally,
    opposite: Tally,
    passages: Tally,
    by_state: BTreeMap<String, Tally>,
    by_language: BTreeMap<String, Tally>,
}

fn opposite(one: Option<Tone>, other: Option<Tone>) -> bool {
    matches!(
        (one, other),
        (Some(Tone::Positive), Some(Tone::Negative)) | (Some(Tone::Negative), Some(Tone::Positive))
    )
}

/// The key of a state in a report.
fn state_key(state: LabelState) -> String {
    serde_json::to_value(state)
        .ok()
        .and_then(|value| value.as_str().map(str::to_owned))
        .unwrap_or_default()
}

impl Counts {
    fn count(&mut self, case: &Case, label: &Label, ruled: &Ruled<'_>, request: &JudgeRequest) {
        let right = ruled.state() == Some(label.state);
        self.states.add(right);
        self.by_state
            .entry(state_key(label.state))
            .or_default()
            .add(right);
        self.by_language
            .entry(case.language.clone())
            .or_default()
            .add(right);
        let real = label.state == LabelState::Named;
        if real {
            self.mentions.add(ruled.named());
            self.tone.add(ruled.named() && ruled.tone() == label.tone);
            self.opposite.add(opposite(label.tone, ruled.tone()));
        } else {
            self.false_mentions.add(ruled.named());
        }
        self.count_recommended(label.recommended, ruled.recommended());
        if let Some(evidence) = &label.evidence {
            let holds = ruled
                .passage(request)
                .is_some_and(|passage| passage.contains(evidence.as_str()));
            self.passages.add(holds);
        }
    }

    /// The F1 of recommendations as a tally: twice the true ones, over twice the true ones and every miss.
    fn count_recommended(&mut self, labelled: bool, ruled: bool) {
        match (labelled, ruled) {
            (true, true) => {
                self.recommended.right += 2;
                self.recommended.total += 2;
            }
            (true, false) | (false, true) => self.recommended.total += 1,
            (false, false) => {}
        }
    }

    fn worst_language(&self) -> Tally {
        let bound = Bound::AtLeast;
        self.by_language
            .values()
            .copied()
            .min_by(|one, other| one.share(bound).total_cmp(&other.share(bound)))
            .unwrap_or_default()
    }

    fn figures(&self) -> Vec<Figure> {
        let tallies = [
            self.states,
            self.mentions,
            self.false_mentions,
            self.recommended,
            self.tone,
            self.opposite,
            self.passages,
            self.worst_language(),
        ];
        TARGETS
            .iter()
            .zip(tallies)
            .map(|((name, target, bound), tally)| {
                let value = tally.share(*bound);
                let met = match bound {
                    Bound::AtLeast => value >= *target,
                    Bound::AtMost => value <= *target,
                };
                Figure {
                    name: (*name).to_owned(),
                    count: tally.right,
                    total: tally.total,
                    value,
                    target: *target,
                    bound: *bound,
                    met,
                }
            })
            .collect()
    }
}

/// The report of a judge on the held-out part of a set, from its verdicts by answer.
#[must_use]
pub fn report(
    set: &Set,
    judge_version: &str,
    by_name_only: bool,
    judged: &BTreeMap<String, Judged>,
) -> Report {
    let mut counts = Counts::default();
    let mut answers = 0;
    let held_out = set.answers.iter().filter(|case| case.part == Part::HeldOut);
    for case in held_out {
        answers += 1;
        let request = set.request(case);
        let verdicts = judged.get(&case.id);
        for label in &case.labels {
            let ruled = Ruled::of(label, &request, verdicts);
            counts.count(case, label, &ruled, &request);
        }
    }
    let figures = counts.figures();
    let met = figures.iter().all(|figure| figure.met);
    Report {
        judge_version: judge_version.to_owned(),
        set_version: set.version.clone(),
        by_name_only,
        answers,
        labels: counts.states.total,
        figures,
        states: counts.by_state,
        languages: counts.by_language,
        met,
    }
}
