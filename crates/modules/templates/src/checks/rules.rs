// SPDX-License-Identifier: Apache-2.0
//! The rules. Which one holds, its numbers and its sentence stand in the book. Here stands how each is counted.

use std::collections::BTreeSet;
use std::slice;

use ever_pinler_readability::analyze;
use ever_pinler_templates_api::{FieldName, LinkTo, TemplateText};
use ever_pinler_text_rules::words::words as normal;
use serde::{Deserialize, Serialize};

use super::book::{Book, Rule, Words};
use super::phrases::{Phrases, Plain};
use super::said::{Part, Reading, Said, VALUE};
use super::words::{count_of, in_capitals, longer_than, nearest, words};
use crate::fields;
use crate::tables::kinds::{StoredKind, StoredPurpose};

/// How much of somebody's words a sentence repeats, in characters.
const REPEATED: usize = 60;

/// The longest text between brackets that is looked at, in characters.
const GAP: usize = 64;

/// How much of a text says how hard it is to read, in characters. No longer one is written, and measuring takes time.
const MEASURED: usize = 100_000;

/// What a text is, as far as the rules ask.
#[derive(Debug, Clone, Copy)]
pub(crate) struct About<'a> {
    pub(crate) kind: StoredKind,
    pub(crate) purpose: StoredPurpose,
    pub(crate) language: &'a str,
}

impl<'a> About<'a> {
    /// `de-AT` is read by the rules of `de`.
    pub(super) fn main_language(&self) -> &'a str {
        self.language.split('-').next().unwrap_or_default()
    }
}

/// What a rule found.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Finding {
    /// The name of the rule.
    pub(crate) rule: String,
    /// Whether the text cannot be approved before this is gone.
    pub(crate) holds: bool,
    pub(crate) says: String,
    /// Where it is, such as `subject` or `blocks.3`. Nothing when it is about the whole text.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) place: Option<String>,
}

/// What the rules say about a text.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Checked {
    /// What holds the text comes first.
    pub(crate) findings: Vec<Finding>,
    /// What nobody measured in this language, in a sentence for each.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub(crate) not_measured: Vec<String>,
}

impl Checked {
    /// Whether something keeps the text from being approved.
    pub(crate) fn holds(&self) -> bool {
        self.findings.iter().any(|finding| finding.holds)
    }

    /// Adds what somebody else found.
    pub(crate) fn add(&mut self, findings: Vec<Finding>) {
        self.findings.extend(findings);
        self.put_in_order();
    }

    fn put_in_order(&mut self) {
        self.findings.sort_by_key(|finding| !finding.holds);
    }
}

/// Reads a text by all rules of the book.
pub(crate) fn check(book: &Book, text: &TemplateText, about: &About<'_>) -> Checked {
    let reading = Reading::of(text);
    let mut look = Look {
        book,
        about,
        language: about.main_language(),
        plain: reading.all().map(|said| Plain::of(&said.typed)).collect(),
        reading,
        found: Checked::default(),
    };
    look.missing();
    look.fields();
    look.left_over();
    look.links_and_pictures();
    look.subject_and_preview();
    look.manner();
    look.what_to_do();
    look.length();
    look.found.put_in_order();
    look.found
}

struct Look<'a> {
    book: &'a Book,
    about: &'a About<'a>,
    language: &'a str,
    reading: Reading,
    /// The words of each line of the reading.
    plain: Vec<Plain>,
    found: Checked,
}

impl<'a> Look<'a> {
    fn rule(&self, name: &str) -> Option<&'a Rule> {
        self.book.rule(name, self.about)
    }

    fn words(&self) -> Option<&'a Words> {
        self.book.words(self.language)
    }

    fn note(&mut self, name: &str, place: Option<&str>, holds: bool, says: String) {
        self.found.findings.push(Finding {
            rule: name.to_owned(),
            holds,
            says,
            place: place.map(str::to_owned),
        });
    }

    /// Notes what the rule says, when the text has the rule at all.
    fn say(&mut self, name: &str, place: Option<&str>, values: &[(&str, &str)]) {
        if let Some(rule) = self.rule(name) {
            self.note(name, place, rule.holds, filled(&rule.says, values));
        }
    }

    /// Notes the count of something when it is more than the rule allows.
    fn more_than(&mut self, name: &str, place: Option<&str>, count: usize) {
        let most = self.rule(name).and_then(|rule| rule.most);
        if let Some(most) = most.filter(|most| count > *most) {
            let (count, most) = (count.to_string(), most.to_string());
            self.say(name, place, &[("n", &count), ("most", &most)]);
        }
    }

    fn missing(&mut self) {
        if is_blank(&self.reading.subject) {
            self.say("no-subject", Some("subject"), &[]);
        }
        let is_picture = |(_, part): &(String, Part)| matches!(part, Part::Picture(_));
        let has_picture = self.reading.parts.iter().any(is_picture);
        if !has_picture && self.reading.lines.iter().all(is_blank) {
            self.say("no-text", Some("blocks"), &[]);
        }
    }

    fn fields(&mut self) {
        let mut unknown = BTreeSet::new();
        let mut empty = BTreeSet::new();
        for (place, part) in self.reading.parts.clone() {
            let (name, is_safe) = match part {
                Part::Field { name, is_safe } => (name, is_safe),
                Part::Asked(name) => (name, true),
                _ => continue,
            };
            match fields::find(self.about.kind, name.as_str()) {
                None if unknown.insert(name.clone()) => self.unknown(&name, &place),
                Some(field)
                    if field.can_be_empty
                        && !is_safe
                        && empty.insert((place.clone(), name.clone())) =>
                {
                    let values = [("field", name.as_str())];
                    self.say("field-can-be-empty", Some(&place), &values);
                }
                _ => {}
            }
        }
    }

    fn unknown(&mut self, name: &FieldName, place: &str) {
        let Some(rule) = self.rule("unknown-field") else {
            return;
        };
        let mut says = filled(&rule.says, &[("field", name.as_str())]);
        let names = fields::known(Some(self.about.kind)).map(|field| field.name);
        if let (Some(hint), Some(nearest)) = (&rule.nearest, nearest(name.as_str(), names)) {
            says.push(' ');
            says.push_str(&filled(hint, &[("nearest", nearest)]));
        }
        self.note("unknown-field", Some(place), rule.holds, says);
    }

    fn left_over(&mut self) {
        let Some(rule) = self.rule("left-over") else {
            return;
        };
        let list = self.words().map(|words| &words.left_over);
        let of_language = list.iter().flat_map(|list| &list.texts);
        let texts = rule.everywhere.iter().chain(of_language);
        let texts = Phrases::new(texts.map(String::as_str));
        let in_brackets = list.map_or(&[][..], |list| list.in_brackets.as_slice());

        let mut found = BTreeSet::new();
        for (said, plain) in self.reading.all().zip(&self.plain) {
            let texts = texts.in_lines(slice::from_ref(plain));
            let all = texts.into_iter().chain(gaps(&said.typed, in_brackets));
            found.extend(all.map(|text| (said.place.clone(), text.to_owned())));
        }
        for (place, part) in &self.reading.parts {
            let written = match part {
                Part::Link { to, .. } | Part::Button { to, .. } => match to {
                    LinkTo::Address { address, .. } => address,
                    LinkTo::Given(_) => continue,
                },
                Part::Picture(words) => words,
                _ => continue,
            };
            let texts = texts.in_lines(&[Plain::of(written)]);
            found.extend(
                texts
                    .into_iter()
                    .map(|text| (place.clone(), text.to_owned())),
            );
        }
        for (place, text) in found {
            self.say("left-over", Some(&place), &[("text", &text)]);
        }
    }

    fn links_and_pictures(&mut self) {
        for (place, part) in self.reading.parts.clone() {
            match part {
                Part::Button { label, to } if !leads(&to) => {
                    self.say("leads-nowhere", Some(&place), &[("label", &quoted(&label))]);
                }
                Part::Link { label, to } if !leads(&to) => {
                    if let Some(rule) = self.rule("leads-nowhere") {
                        let says = rule.of_a_link.as_ref().unwrap_or(&rule.says);
                        let says = filled(says, &[("label", &quoted(&label))]);
                        self.note("leads-nowhere", Some(&place), rule.holds, says);
                    }
                }
                // Without words it only decorates. A picture that opens a page never does.
                Part::Link { label, .. } if label.trim().is_empty() => {
                    self.say("picture-without-words", Some(&place), &[]);
                }
                _ => {}
            }
        }
    }

    fn subject_and_preview(&mut self) {
        let subject = self.reading.subject.read.trim().to_owned();
        let preview = self.reading.preview.read.trim().to_owned();
        let length = subject.chars().count();
        self.more_than("subject-too-long", Some("subject"), length);
        let fewest = self.rule("subject-too-short").and_then(|rule| rule.fewest);
        if length > 0 && fewest.is_some_and(|fewest| whole(length) < fewest) {
            self.say(
                "subject-too-short",
                Some("subject"),
                &[("n", &length.to_string())],
            );
        }
        if preview.is_empty() {
            self.say("no-preview", Some("preview"), &[]);
        } else if normal(&preview) == normal(&subject) {
            self.say("preview-like-subject", Some("preview"), &[]);
        }
    }

    /// How the text speaks: words, capitals, marks, and whom it talks about.
    fn manner(&mut self) {
        let typed = joined(self.reading.all().map(|said| said.typed.as_str()));
        if let Some(rule) = self.rule("capitals") {
            let letters = rule.letters.unwrap_or(1);
            self.more_than("capitals", None, in_capitals(&typed, letters));
        }
        self.more_than("exclamation-marks", None, typed.matches('!').count());
        let Some(words) = self.words() else {
            return;
        };
        let spam = Phrases::new(words.spam()).in_lines(&self.plain);
        if !spam.is_empty() {
            self.say("spam-words", None, &[("words", &spam.join(", "))]);
        }
        let we = count_of(&words.we, &typed);
        let you = count_of(&words.you, &typed);
        if we > you {
            let values = [("we", &*we.to_string()), ("you", &*you.to_string())];
            self.say("more-we-than-you", None, &values);
        }
    }

    fn what_to_do(&mut self) {
        let is_button = |(_, part): &&(String, Part)| matches!(part, Part::Button { .. });
        let buttons = self.reading.parts.iter().filter(is_button).count();
        let asks = |said: &Said| said.read.contains(['?', '？', '؟']);
        if buttons == 0 && !self.reading.lines.iter().any(asks) {
            self.say("nothing-to-do", None, &[]);
        }
        self.more_than("many-buttons", None, buttons);
    }

    fn length(&mut self) {
        let read = joined(self.reading.lines.iter().map(|said| said.read.as_str()));
        let count = words(&read).count();
        self.more_than("letter-too-long", None, count);

        let rule = self.rule("long-sentences");
        if let Some((rule, most)) = rule.and_then(|rule| Some((rule, rule.most?))) {
            let short_forms = self.words().map_or(&[][..], |words| &words.short_forms);
            let lines = self.reading.lines.iter();
            let long: usize = lines
                .map(|said| longer_than(most, &said.read, short_forms))
                .sum();
            let says = match long {
                1 => rule.one.as_ref().unwrap_or(&rule.says),
                _ => &rule.says,
            };
            if long > 0 {
                let values = [("n", &*long.to_string()), ("most", &*most.to_string())];
                self.note("long-sentences", None, rule.holds, filled(says, &values));
            }
        }
        self.reading_ease(&read, count);
    }

    fn reading_ease(&mut self, read: &str, count: usize) {
        let Some(rule) = self.rule("hard-to-read") else {
            let says = self.book.not_measured("hard-to-read");
            self.found.not_measured.extend(says.map(str::to_owned));
            return;
        };
        if count < rule.words.unwrap_or(1) {
            return;
        }
        let end = read.char_indices().nth(MEASURED);
        let measured = end.map_or(read, |(end, _)| &read[..end]);
        let ease = analyze(measured).flesch_reading_ease;
        if rule.fewest.is_some_and(|fewest| ease < fewest) {
            let ease = format!("{:.0}", ease.max(0.0));
            self.say("hard-to-read", None, &[("n", &ease)]);
        }
    }
}

/// How the book names a purpose.
pub(super) const fn purpose(purpose: StoredPurpose) -> &'static str {
    match purpose {
        StoredPurpose::Service => "service",
        StoredPurpose::Marketing => "marketing",
        StoredPurpose::Outreach => "outreach",
        StoredPurpose::Reply => "reply",
    }
}

/// Nothing is written there, for nobody.
fn is_blank(said: &Said) -> bool {
    said.read.trim().is_empty() && said.typed.trim_matches([VALUE, ' ', '\n']).is_empty()
}

#[expect(
    clippy::cast_precision_loss,
    reason = "the longest subject has 200 characters"
)]
fn whole(count: usize) -> f64 {
    count as f64
}

/// Puts values in the places of a sentence. What stands in a value is never read as a place.
pub(super) fn filled(sentence: &str, values: &[(&str, &str)]) -> String {
    let mut whole = String::with_capacity(sentence.len());
    let mut rest = sentence;
    while let Some((before, after)) = rest.split_once('{') {
        whole.push_str(before);
        let value = after.split_once('}').and_then(|(name, after)| {
            let value = values.iter().find(|(known, _)| *known == name)?.1;
            Some((value, after))
        });
        if let Some((value, after)) = value {
            whole.push_str(value);
            rest = after;
        } else {
            whole.push('{');
            rest = after;
        }
    }
    whole.push_str(rest);
    whole
}

/// The words on a button, short enough for a sentence.
fn quoted(label: &str) -> String {
    let label = label.trim();
    if label.is_empty() {
        return "without words".to_owned();
    }
    match label.char_indices().nth(REPEATED) {
        Some((end, _)) => format!("\"{}…\"", label[..end].trim_end()),
        None => format!("\"{label}\""),
    }
}

fn joined<'a>(lines: impl Iterator<Item = &'a str>) -> String {
    lines.collect::<Vec<_>>().join("\n\n")
}

/// Places that somebody forgot to fill in, such as `[Name]`.
fn gaps<'a>(typed: &'a str, words: &'a [String]) -> impl Iterator<Item = &'a str> {
    typed.char_indices().filter_map(|(start, open)| {
        let close = match open {
            '[' => ']',
            '<' => '>',
            '{' => '}',
            _ => return None,
        };
        let inside = &typed[start + open.len_utf8()..];
        let mut near = inside.char_indices().take(GAP);
        // Of `{{name}}` the inner pair is the gap.
        let (end, first) = near.find(|(_, one)| *one == close || *one == open)?;
        if first == open {
            return None;
        }
        let written = normal(&inside[..end]);
        let end = start + open.len_utf8() + end + close.len_utf8();
        words.contains(&written).then(|| &typed[start..end])
    })
}

/// Whether a link opens something: a page or a new mail.
fn leads(to: &LinkTo) -> bool {
    let LinkTo::Address { address, .. } = to else {
        return true;
    };
    let address = address.trim();
    if let Some(page) = address.strip_prefix("https://") {
        return page.starts_with(char::is_alphanumeric);
    }
    address
        .strip_prefix("mailto:")
        .is_some_and(|mail| mail.contains('@'))
}
