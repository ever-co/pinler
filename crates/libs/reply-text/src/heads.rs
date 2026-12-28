// SPDX-License-Identifier: Apache-2.0
//! What mail programs write above a mail they quote.

/// "Ana wrote", in the languages that are known.
const WROTE: [&str; 6] = [
    "wrote",
    "schrieb",
    "a écrit",
    "escribió",
    "ha scritto",
    "schreef",
];
/// How such a line begins, when it does not begin with the name and the address.
const OPENERS: [&str; 6] = ["on", "am", "le", "el", "il", "op"];
/// Sender, time, recipient and subject of the quoted mail. A program writes them in one language.
const LABELS: [[&[&str]; 4]; 6] = [
    [&["from"], &["sent", "date"], &["to"], &["subject"]],
    [&["von"], &["gesendet", "datum"], &["an"], &["betreff"]],
    [&["de"], &["envoyé", "date"], &["à"], &["objet"]],
    [
        &["de"],
        &["enviado", "enviado el", "fecha"],
        &["para"],
        &["asunto"],
    ],
    [&["da"], &["inviato", "data"], &["a"], &["oggetto"]],
    [&["van"], &["verzonden", "datum"], &["aan"], &["onderwerp"]],
];
const LINES_OF_LABELS: usize = 8;
const LINES_OF_SENTENCE: usize = 3;
const LONGEST_SENTENCE: usize = 400;

/// The head of a quoted mail.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Head {
    /// "On Friday Ana wrote:", which ends before the line with this number.
    Sentence {
        first: usize,
        end: usize,
        /// It names an address or an hour, so no person wrote it as a sentence of the text.
        is_certain: bool,
    },
    /// Sender, time and subject on lines of their own.
    Labels { first: usize },
}

/// The first head in these lines.
pub(crate) fn first_head(lines: &[&str]) -> Option<Head> {
    (0..lines.len()).find_map(|at| {
        if has_labels(lines, at) {
            return Some(Head::Labels {
                first: above(lines, at),
            });
        }
        let end = sentence_end(lines, at)?;
        // The line before may be the last one of the text.
        let first = (at..end)
            .rev()
            .find(|first| sentence_end(lines, *first) == Some(end))?;
        let sentence = lines.get(first..end)?.join(" ");
        let is_certain = sentence.contains('@') || has_hour(&sentence);
        Some(Head::Sentence {
            first: above(lines, first),
            end,
            is_certain,
        })
    })
}

fn sentence_end(lines: &[&str], first: usize) -> Option<usize> {
    let mut sentence = String::new();
    for (place, line) in lines.iter().enumerate().skip(first).take(LINES_OF_SENTENCE) {
        let line = line.trim();
        if line.is_empty()
            || line.starts_with('>')
            || sentence.len() + line.len() > LONGEST_SENTENCE
        {
            return None;
        }
        sentence = format!("{sentence} {line}");
        if is_sentence(sentence.trim(), lines.get(first)?) {
            return Some(place + 1);
        }
    }
    None
}

fn is_sentence(text: &str, first_line: &str) -> bool {
    if !text.ends_with(':') || !text.contains(|sign: char| sign.is_ascii_digit()) {
        return false;
    }
    let text = text.to_lowercase();
    let words: Vec<&str> = text
        .split(|sign: char| !sign.is_alphanumeric())
        .filter(|word| !word.is_empty())
        .collect();
    let opens =
        words.first().is_some_and(|word| OPENERS.contains(word)) || first_line.contains('@');
    let line = format!(" {} ", words.join(" "));
    opens
        && WROTE
            .iter()
            .any(|wrote| line.contains(&format!(" {wrote} ")))
}

/// `9:05` or `09.05`.
fn has_hour(text: &str) -> bool {
    let signs: Vec<char> = text.chars().collect();
    signs.windows(4).any(|signs| {
        matches!(signs, [hour, ':' | '.', tens, ones] if hour.is_ascii_digit() && tens.is_ascii_digit() && ones.is_ascii_digit())
    })
}

fn has_labels(lines: &[&str], first: usize) -> bool {
    let Some(sender) = lines.get(first).and_then(|line| label(line)) else {
        return false;
    };
    let following = lines.iter().skip(first + 1).take(LINES_OF_LABELS - 1);
    let following: Vec<String> = following.filter_map(|line| label(line)).collect();
    LABELS.iter().any(|[from, others @ ..]| {
        let stands = |names: &&&[&str]| {
            following
                .iter()
                .any(|label| names.contains(&label.as_str()))
        };
        from.contains(&sender.as_str()) && others.iter().filter(stands).count() >= 2
    })
}

/// The word before the colon, without the stars of bold text.
fn label(line: &str) -> Option<String> {
    let (label, _) = line.split_once(':')?;
    let label = label.trim_matches(|sign: char| sign == '*' || sign.is_whitespace());
    (label.len() <= 20 && !label.is_empty()).then(|| label.to_lowercase())
}

/// Some programs draw a line above the head, with or without words in it.
fn above(lines: &[&str], first: usize) -> usize {
    let is_drawn = |line: &str| {
        let line = line.trim();
        line.starts_with("-----") || line.starts_with("_____") || line.starts_with("=====")
    };
    let mut before = lines
        .iter()
        .enumerate()
        .take(first)
        .rev()
        .filter(|(_, line)| !line.trim().is_empty());
    before
        .next()
        .filter(|(_, line)| is_drawn(line))
        .map_or(first, |(place, _)| place)
}
