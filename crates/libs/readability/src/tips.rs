// SPDX-License-Identifier: Apache-2.0
//! What to change in a text, in words, with its own numbers.

use ever_pinler_stable_json::number_text;

use crate::markup::shown;
use crate::{LONG_SENTENCE_WORDS, Report, ratio, whole};

const TARGET_GRADE: f64 = 8.0;
const COLLEGE_GRADE: f64 = 13.0;
const LONG_AVERAGE_SENTENCE: f64 = 20.0;
const COMPLEX_WORD_SHARE: f64 = 0.15;
const PASSIVE_SHARE: f64 = 0.1;
const LONG_PARAGRAPH_WORDS: f64 = 150.0;

/// What the tips are made of.
pub(crate) struct Findings<'a> {
    pub(crate) report: &'a Report,
    /// The phrases that look passive.
    pub(crate) passive: &'a [&'a str],
}

pub(crate) fn tips(findings: &Findings<'_>) -> Vec<String> {
    let tips = [
        long_sentences(findings.report.long_sentence_count),
        grade(findings.report.flesch_kincaid_grade),
        sentence_length(findings.report.average_sentence_length),
        complex_words(findings.report),
        passive(findings),
        paragraphs(findings.report),
    ];
    tips.into_iter().flatten().collect()
}

fn long_sentences(count: usize) -> Option<String> {
    match count {
        0 => None,
        1 => Some(format!(
            "1 sentence has more than {LONG_SENTENCE_WORDS} words. Split it."
        )),
        _ => Some(format!(
            "{count} sentences have more than {LONG_SENTENCE_WORDS} words. Split them."
        )),
    }
}

fn grade(grade: f64) -> Option<String> {
    if grade <= TARGET_GRADE + 1.0 {
        return None;
    }
    let level = if grade >= COLLEGE_GRADE {
        "college level"
    } else {
        "high school level"
    };
    Some(format!(
        "Grade {} is {level}. Aim for grade {TARGET_GRADE} for a general audience.",
        number_text(grade)
    ))
}

fn sentence_length(average: f64) -> Option<String> {
    let average_text = number_text(average);
    (average > LONG_AVERAGE_SENTENCE)
        .then(|| format!("Sentences average {average_text} words. Aim for 15 to 20."))
}

fn complex_words(report: &Report) -> Option<String> {
    let count = report.complex_words;
    let share = ratio(count, report.words);
    let percent = whole(share * 100.0);
    (share > COMPLEX_WORD_SHARE).then(|| {
        format!(
            "{count} words have three or more syllables ({percent}% of the text). Use shorter words where you can."
        )
    })
}

fn passive(Findings { report, passive }: &Findings<'_>) -> Option<String> {
    let example = shown(passive.first()?).to_lowercase();
    let count = passive.len();
    if ratio(count, report.sentences) <= PASSIVE_SHARE {
        return None;
    }
    if count == 1 {
        return Some(format!(
            "1 phrase looks passive: \"{example}\". Use the active voice where you can."
        ));
    }
    Some(format!(
        "{count} phrases look passive, like \"{example}\". Use the active voice where you can."
    ))
}

fn paragraphs(report: &Report) -> Option<String> {
    let average = whole(ratio(report.words, report.paragraphs));
    (average > LONG_PARAGRAPH_WORDS).then(|| {
        format!("Paragraphs average {average} words. Break them up so the page is easier to scan.")
    })
}
