// SPDX-License-Identifier: Apache-2.0
//! Every sentence a visitor can read, in one language: a file `page-texts.<language>.yaml`.

use std::collections::BTreeMap;

use ever_pinler_core::language::Language;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use time::Date;

use crate::amount::Amount;
use crate::fault::Fault;
use crate::unread::{Unread, yaml};

/// The sentences of one language. A word in braces, such as `{count}`, is replaced.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
#[schemars(title = "The sentences of a page")]
pub struct PageTexts {
    /// The language.
    pub language: Language,
    /// Its name in the language itself.
    pub name: String,
    /// The side a line begins on.
    pub direction: Direction,
    /// Who speaks the language and read the file. Empty until somebody did.
    pub read_by: Option<String>,
    /// The day they read it.
    #[schemars(extend("format" = "date"))]
    pub read_on: Option<String>,
    /// How numbers are written.
    pub numbers: Numbers,
    /// A day, with `{day}`, `{month}` and `{year}`.
    pub day: String,
    /// A day with a time, with `{day}` for the day above and `{time}`.
    pub day_and_time: String,
    /// The months, as they stand in a day.
    #[schemars(length(equal = 12))]
    pub months: Vec<String>,
    /// Beside the fields.
    pub fields: FieldTexts,
    /// Around the form.
    pub form: FormTexts,
    /// After sending.
    pub thanks: ThanksTexts,
    /// When a page shows no form.
    pub states: StateTexts,
    /// "Report this page".
    pub report: ReportTexts,
    /// What is wrong with a value, and how it is right.
    pub errors: ErrorTexts,
}

/// The side a line begins on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum Direction {
    /// From left to right.
    Ltr,
    /// From right to left.
    Rtl,
}

impl Direction {
    /// The word HTML has for it.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Ltr => "ltr",
            Self::Rtl => "rtl",
        }
    }
}

/// How numbers are written.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Numbers {
    /// The sign before the part below one.
    pub decimal: String,
    /// The sign between thousands.
    pub thousands: String,
}

/// A sentence with a number. Which one is used depends on the number and the language.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Plural {
    /// For one.
    #[serde(default)]
    pub one: Option<String>,
    /// For two, in Arabic and Hebrew.
    #[serde(default)]
    pub two: Option<String>,
    /// For a few, in Arabic and Polish.
    #[serde(default)]
    pub few: Option<String>,
    /// For many, in Arabic.
    #[serde(default)]
    pub many: Option<String>,
    /// For every other number.
    pub other: String,
}

/// Beside the fields.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct FieldTexts {
    /// Behind the label of a field that can stay empty.
    pub optional: String,
    /// The first line of a list, before anything is chosen.
    pub choose: String,
    /// Below several choices when not all can be taken, with `{count}`.
    pub at_most: Plural,
    /// Before a field that depends on a choice, for browsers that cannot hide it, with `{choice}` and `{field}`.
    pub only_if_chosen: String,
    /// Before a field that depends on a tick, with `{field}`.
    pub only_if_ticked: String,
    /// Below a day, for browsers without a calendar.
    pub day_help: String,
    /// A tick that is set, where an answer is shown again.
    pub ticked: String,
    /// A tick that is not set, where an answer is shown again.
    pub not_ticked: String,
}

/// Around the form.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct FormTexts {
    /// The button, when the form has no words of its own for it.
    pub send: String,
    /// The line above the errors, with `{count}`.
    pub to_change: Plural,
    /// The title of the page with errors, with `{title}`.
    pub title_with_errors: String,
    /// What is read aloud before a sentence about an error.
    pub error: String,
    /// Who gets the answer, with `{company}`.
    pub who_gets_it: String,
    /// The link to the privacy page.
    pub privacy: String,
    /// The label of the field that only programs fill in.
    pub leave_empty: String,
    /// The label of the line with the other languages.
    pub languages: String,
    /// The heading of the questions.
    pub questions: String,
    /// The page was open for more than a day.
    pub press_again: String,
    /// Too many answers from one network, with `{count}` minutes.
    pub try_again_in: Plural,
    /// Too many answers from one network, or to one form, in a day.
    pub try_again_tomorrow: String,
}

/// After sending.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ThanksTexts {
    /// The heading, when the form has no words of its own.
    pub heading: String,
    /// The line below it.
    pub text: String,
    /// The line for somebody who ticked news, the same for everybody.
    pub news: String,
    /// The heading above what was sent.
    pub what_you_sent: String,
}

/// When a page shows no form.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct StateTexts {
    /// There is no such page.
    pub not_found: String,
    /// What to do then.
    pub not_found_help: String,
    /// The form opens later, with `{time}`.
    pub planned: String,
    /// The form is closed.
    pub closed: String,
    /// The page was taken offline.
    pub offline: String,
    /// The form closed while somebody was filling it in. What they typed stands below.
    pub closed_meanwhile: String,
    /// Something went wrong here.
    pub failed: String,
}

/// "Report this page".
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ReportTexts {
    /// The link at the end of every page, and the heading of the page it leads to.
    pub link: String,
    /// Who reads the report.
    pub who_reads_it: String,
    /// The question above the reasons.
    pub reason: String,
    /// It asks for passwords or money under a false name.
    pub fraud: String,
    /// It pretends to be somebody else.
    pub pretends: String,
    /// It is forbidden or hurts somebody.
    pub harmful: String,
    /// It is something else.
    pub other: String,
    /// The label of the text.
    pub more: String,
    /// The button.
    pub send: String,
    /// After it was sent.
    pub thanks: String,
}

/// What is wrong with a value, and how it is right.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ErrorTexts {
    /// It is needed and empty.
    pub needed: String,
    /// A choice is needed.
    pub needed_choice: String,
    /// The tick is needed.
    pub needed_tick: String,
    /// It is no e-mail address.
    pub email: String,
    /// The e-mail address has other letters before the @.
    pub email_letters: String,
    /// It is no web address.
    pub web_address: String,
    /// It is no number of a telephone.
    pub phone: String,
    /// It is no country of the list.
    pub country: String,
    /// It is no number.
    pub number: String,
    /// The number is too low, with `{number}`.
    pub number_low: String,
    /// The number is too high, with `{number}`.
    pub number_high: String,
    /// It is no day.
    pub day: String,
    /// The day is too early, with `{day}`.
    pub day_early: String,
    /// The day is too late, with `{day}`.
    pub day_late: String,
    /// The text is too long, with `{count}` for what fits and `{now}` for what it has.
    pub too_long: Plural,
    /// It is none of the choices.
    pub choice: String,
    /// Too many choices, with `{count}`.
    pub too_many: Plural,
    /// A value nobody types was changed.
    pub changed: String,
    /// All values together are too large.
    pub too_large: String,
    /// It has a form nobody can read.
    pub odd: String,
}

impl PageTexts {
    /// The sentences of a file. A sentence that is empty, that misses a word in braces or has an unknown one is refused, and so
    /// is a number without the forms its language has.
    pub fn read(text: &str) -> Result<Self, Unread> {
        let texts: Self = yaml(text)?;
        if texts.months.len() != 12 || texts.months.iter().any(String::is_empty) {
            return Err(Unread("there are 12 months".to_owned()));
        }
        for one in texts.sentences() {
            check_sentence(one.name, one.text, one.words)?;
        }
        for (name, plural, expected) in texts.plurals() {
            check_plural(name, plural, expected, &texts.language)?;
        }
        Ok(texts)
    }

    /// The JSON Schema of the files.
    #[must_use]
    pub fn schema() -> schemars::Schema {
        schemars::schema_for!(Self)
    }

    /// What is wrong with a value and how it is right, in one sentence.
    #[must_use]
    pub fn say(&self, fault: &Fault) -> String {
        let errors = &self.errors;
        let whole = match fault {
            Fault::Needed => &errors.needed,
            Fault::NeededChoice => &errors.needed_choice,
            Fault::NeededTick => &errors.needed_tick,
            Fault::Email => &errors.email,
            Fault::EmailLetters => &errors.email_letters,
            Fault::WebAddress => &errors.web_address,
            Fault::Phone => &errors.phone,
            Fault::Country => &errors.country,
            Fault::Number => &errors.number,
            Fault::Day => &errors.day,
            Fault::Choice => &errors.choice,
            Fault::Changed => &errors.changed,
            Fault::TooLarge => &errors.too_large,
            Fault::Odd => &errors.odd,
            Fault::NumberLow(least) => {
                return with_number(&errors.number_low, &self.number(*least));
            }
            Fault::NumberHigh(most) => {
                return with_number(&errors.number_high, &self.number(*most));
            }
            Fault::DayEarly(day) => return fill(&errors.day_early, &[("day", &self.day(*day))]),
            Fault::DayLate(day) => return fill(&errors.day_late, &[("day", &self.day(*day))]),
            Fault::TooMany(most) => return self.count(&errors.too_many, usize::from(*most)),
            Fault::TooLong { most, now } => {
                let sentence = errors.too_long.of(*most, &self.language);
                let (count, now) = (self.whole(*most), self.whole(*now));
                return fill(sentence, &[("count", &count), ("now", &now)]);
            }
        };
        whole.clone()
    }

    /// A sentence with a number.
    #[must_use]
    pub fn count(&self, plural: &Plural, count: usize) -> String {
        fill(
            plural.of(count, &self.language),
            &[("count", &self.whole(count))],
        )
    }

    /// A number as the language writes it.
    #[must_use]
    pub fn number(&self, number: Amount) -> String {
        let text = number.to_string();
        let (sign, digits) = match text.strip_prefix('-') {
            Some(digits) => ("-", digits),
            None => ("", text.as_str()),
        };
        let (whole, rest) = digits.split_once('.').unwrap_or((digits, ""));
        let whole = in_groups(whole, &self.numbers.thousands);
        if rest.is_empty() {
            return format!("{sign}{whole}");
        }
        format!("{sign}{whole}{}{rest}", self.numbers.decimal)
    }

    /// A day in words, such as `4 March 2027`.
    #[must_use]
    pub fn day(&self, day: Date) -> String {
        let month = usize::from(u8::from(day.month())) - 1;
        let month = self.months.get(month).map_or("", String::as_str);
        let (number, year) = (day.day().to_string(), day.year().to_string());
        fill(
            &self.day,
            &[("day", &number), ("month", month), ("year", &year)],
        )
    }

    /// A day with a time that is written already, such as `09:00`.
    #[must_use]
    pub fn day_and_time(&self, day: Date, time: &str) -> String {
        fill(
            &self.day_and_time,
            &[("day", &self.day(day)), ("time", time)],
        )
    }

    fn whole(&self, count: usize) -> String {
        in_groups(&count.to_string(), &self.numbers.thousands)
    }

    /// Every sentence, with the words in braces it needs.
    fn sentences(&self) -> Vec<Sentence<'_>> {
        macro_rules! sentences {
            ($($part:ident { $($name:ident $(($($word:literal),+))?),+ $(,)? })+) => {
                vec![$($(Sentence {
                    name: concat!(stringify!($part), ".", stringify!($name)),
                    text: &self.$part.$name,
                    words: &[$($($word),+)?],
                }),+),+]
            };
        }
        let mut all = sentences! {
            numbers { decimal, thousands }
            fields {
                optional, choose, only_if_chosen("choice", "field"), only_if_ticked("field"), day_help,
                ticked, not_ticked,
            }
            form {
                send, title_with_errors("title"), error, who_gets_it("company"), privacy, leave_empty,
                languages, questions, press_again, try_again_tomorrow,
            }
            thanks { heading, text, news, what_you_sent }
            states {
                not_found, not_found_help, planned("time"), closed, offline, closed_meanwhile, failed,
            }
            report {
                link, who_reads_it, reason, fraud, pretends, harmful, other, more, send, thanks,
            }
            errors {
                needed, needed_choice, needed_tick, email, email_letters, web_address, phone, country,
                number, number_low("number"), number_high("number"), day, day_early("day"),
                day_late("day"), choice, changed, too_large, odd,
            }
        };
        let of_the_file = |name, text, words| Sentence { name, text, words };
        all.push(of_the_file("name", self.name.as_str(), &[]));
        all.push(of_the_file(
            "day",
            self.day.as_str(),
            &["day", "month", "year"],
        ));
        all.push(of_the_file(
            "day_and_time",
            self.day_and_time.as_str(),
            &["day", "time"],
        ));
        all
    }

    fn plurals(&self) -> [(&'static str, &Plural, &'static [&'static str]); 5] {
        [
            ("fields.at_most", &self.fields.at_most, &["count"]),
            ("form.to_change", &self.form.to_change, &["count"]),
            ("form.try_again_in", &self.form.try_again_in, &["count"]),
            ("errors.too_long", &self.errors.too_long, &["count", "now"]),
            ("errors.too_many", &self.errors.too_many, &["count"]),
        ]
    }
}

/// A sentence of a file, with the words in braces it needs, in the order of the alphabet.
struct Sentence<'a> {
    name: &'static str,
    text: &'a str,
    words: &'static [&'static str],
}

/// The form a number has in a language.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Form {
    One,
    Two,
    Few,
    Many,
    Other,
}

impl Form {
    fn of(count: usize, language: &Language) -> Self {
        let (ten, hundred) = (count % 10, count % 100);
        match language.as_str().split('-').next().unwrap_or_default() {
            "fr" | "pt" if count < 2 => Self::One,
            "pl" if (2..=4).contains(&ten) && !(12..=14).contains(&hundred) => Self::Few,
            "ar" | "he" if count == 2 => Self::Two,
            "ar" if (3..=10).contains(&hundred) => Self::Few,
            "ar" if hundred >= 11 => Self::Many,
            _ if count == 1 => Self::One,
            _ => Self::Other,
        }
    }

    /// The forms a language has beside the last one.
    fn all_in(language: &Language) -> &'static [Self] {
        match language.as_str().split('-').next().unwrap_or_default() {
            "ar" => &[Self::One, Self::Two, Self::Few, Self::Many],
            "he" => &[Self::One, Self::Two],
            "pl" => &[Self::One, Self::Few],
            _ => &[Self::One],
        }
    }
}

impl Plural {
    fn of(&self, count: usize, language: &Language) -> &str {
        let own = match Form::of(count, language) {
            Form::One => &self.one,
            Form::Two => &self.two,
            Form::Few => &self.few,
            Form::Many => &self.many,
            Form::Other => &None,
        };
        own.as_deref().unwrap_or(&self.other)
    }

    fn forms(&self) -> BTreeMap<Form, &str> {
        let some = [
            (Form::One, self.one.as_deref()),
            (Form::Two, self.two.as_deref()),
            (Form::Few, self.few.as_deref()),
            (Form::Many, self.many.as_deref()),
        ];
        some.into_iter()
            .filter_map(|(form, text)| Some((form, text?)))
            .collect()
    }
}

fn check_plural(
    name: &str,
    plural: &Plural,
    expected: &[&str],
    language: &Language,
) -> Result<(), Unread> {
    let forms = plural.forms();
    if !forms.keys().eq(Form::all_in(language)) {
        let has: Vec<&Form> = forms.keys().collect();
        let message =
            format!("`{name}` has the forms {has:?} and `other`, and {language} has others");
        return Err(Unread(message));
    }
    check_sentence(name, &plural.other, expected)?;
    for (form, sentence) in forms {
        // "One thing" and "two things" can say the number in words.
        let says_it_in_words = form <= Form::Two && !sentence.contains("{count}");
        let left: Vec<&str> = expected
            .iter()
            .copied()
            .filter(|word| *word != "count")
            .collect();
        check_sentence(
            name,
            sentence,
            if says_it_in_words { &left } else { expected },
        )?;
    }
    Ok(())
}

fn check_sentence(name: &str, sentence: &str, expected: &[&str]) -> Result<(), Unread> {
    if sentence.is_empty() || sentence.trim() != sentence && !name.starts_with("numbers.") {
        return Err(Unread(format!(
            "`{name}` is empty, or has a space at its end"
        )));
    }
    let mut found = words_in_braces(sentence);
    found.sort_unstable();
    if found != expected {
        let message = format!("`{name}` needs the words {expected:?} in braces, and has {found:?}");
        return Err(Unread(message));
    }
    Ok(())
}

fn words_in_braces(sentence: &str) -> Vec<&str> {
    let after = sentence.split('{').skip(1);
    after
        .map(|rest| rest.split('}').next().unwrap_or_default())
        .collect()
}

fn with_number(sentence: &str, number: &str) -> String {
    fill(sentence, &[("number", number)])
}

/// Puts values in the place of the words in braces, in one pass, so that a value with braces is not replaced again.
#[must_use]
pub fn fill(sentence: &str, values: &[(&str, &str)]) -> String {
    let mut parts = sentence.split('{');
    let mut whole = parts.next().unwrap_or_default().to_owned();
    for part in parts {
        let (name, rest) = part.split_once('}').unwrap_or((part, ""));
        let value = values.iter().find(|(known, _)| *known == name);
        whole.push_str(value.map_or("", |(_, value)| value));
        whole.push_str(rest);
    }
    whole
}

/// Four digits stand together, as in a year. From five on they are parted.
fn in_groups(digits: &str, sign: &str) -> String {
    if digits.len() < 5 {
        return digits.to_owned();
    }
    let mut whole = String::new();
    for (place, digit) in digits.chars().enumerate() {
        if place > 0 && (digits.len() - place).is_multiple_of(3) {
            whole.push_str(sign);
        }
        whole.push(digit);
    }
    whole
}
