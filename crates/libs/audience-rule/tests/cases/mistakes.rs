// SPDX-License-Identifier: Apache-2.0
//! What a query in a database gets wrong easily. Each of these mistakes changes the answer to at least one rule of the
//! file, so whoever answers like the file has made none of them.

use ever_pinler_audience_rule::testing::File;
use ever_pinler_audience_rule::{
    Asked, Backend, Fields, Held, OnePerson, check, compared, compared_part, last_days,
};
use ever_pinler_core::id::ContactId;
use ever_pinler_people_api::{FactValue, Rule, RuleTest};
use time::Date;
use unicode_normalization::UnicodeNormalization as _;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Mistake {
    None,
    /// `NULL` for a value that is not known, which `NOT` leaves as it is.
    AnswersNeitherYesNorNo,
    /// "Is none of" as the opposite of "is one of", also for somebody without a value.
    LetsNobodyWithoutAValueOut,
    /// "Is subscribed to the boat letter" for whoever is subscribed to anything.
    ForgetsWhatItIsAbout,
    /// "In the last days" without an end.
    CountsDaysToCome,
    /// "Not in the last days" for whoever has one day before them.
    TakesOneOldDay,
    /// "Is no" for nobody who has a yes as well.
    WantsNoYes,
    /// "Is less than" for nobody who has more as well.
    WantsEveryNumberToBeLess,
    /// `lower()` and nothing else.
    FoldsLettersAlone,
    /// The same with one space between words.
    FoldsLettersAndSpaces,
    /// Accents in one way, but not the wide letters.
    FoldsAccentsAlone,
    /// "Contains" a text without the spaces at its ends.
    TrimsParts,
    /// `LIKE` with the signs of a person as they are.
    EscapesNothing,
    /// The same with `%` and `_` escaped, and not the sign that escapes them.
    ForgetsTheBackslash,
    /// A search for the escaped text, where nothing is escaped.
    LooksForTheEscape,
}

const EVERY_MISTAKE: [Mistake; 14] = [
    Mistake::AnswersNeitherYesNorNo,
    Mistake::LetsNobodyWithoutAValueOut,
    Mistake::ForgetsWhatItIsAbout,
    Mistake::CountsDaysToCome,
    Mistake::TakesOneOldDay,
    Mistake::WantsNoYes,
    Mistake::WantsEveryNumberToBeLess,
    Mistake::FoldsLettersAlone,
    Mistake::FoldsLettersAndSpaces,
    Mistake::FoldsAccentsAlone,
    Mistake::TrimsParts,
    Mistake::EscapesNothing,
    Mistake::ForgetsTheBackslash,
    Mistake::LooksForTheEscape,
];

/// A query with one mistake in it. It answers yes, no or neither, as a database does.
struct Careless<'a> {
    person: OnePerson<'a>,
    mistake: Mistake,
}

impl Backend for Careless<'_> {
    type Part = Option<bool>;

    fn ask(&self, asked: &Asked<'_>) -> Option<bool> {
        let values = self.values_of(asked);
        let is_known = !values.is_empty();
        let answer = match (self.mistake, asked.test) {
            (_, RuleTest::Known | RuleTest::NotKnown) => self.person.ask(asked),
            (Mistake::AnswersNeitherYesNorNo, _) if !is_known => return None,
            (Mistake::LetsNobodyWithoutAValueOut, RuleTest::NoneOf(named)) => {
                let any_of = RuleTest::AnyOf(named.clone());
                !self.person.ask(&Asked {
                    test: &any_of,
                    ..*asked
                })
            }
            (Mistake::ForgetsWhatItIsAbout, _) => self.person.ask(&Asked {
                about: None,
                ..*asked
            }),
            (Mistake::CountsDaysToCome, RuleTest::InLastDays(days)) => {
                let (first, _) = last_days(self.person.now, *days);
                values.iter().any(|value| day_of(value) >= Some(first))
            }
            (Mistake::TakesOneOldDay, RuleTest::NotInLastDays(days)) => {
                let (first, last) = last_days(self.person.now, *days);
                let mut days = values.iter().filter_map(|value| day_of(value));
                days.any(|day| !(first..=last).contains(&day))
            }
            (Mistake::WantsNoYes, RuleTest::IsYes(false)) => {
                is_known && !values.contains(&&FactValue::YesOrNo(true))
            }
            (Mistake::WantsEveryNumberToBeLess, RuleTest::LessThan(most)) => {
                let is_less = |value: &&FactValue| matches!(value, FactValue::Number(number) if number < most);
                is_known && values.iter().all(is_less)
            }
            (_, asks) => {
                let mut texts = values.iter().filter_map(|value| match value {
                    FactValue::Text(text) => Some(text),
                    _ => None,
                });
                let is_text = texts.clone().next().is_some();
                if is_text {
                    texts.any(|text| self.holds(text, asks))
                } else {
                    self.person.ask(asked)
                }
            }
        };
        Some(answer)
    }

    fn held(&self, ids: &[ContactId]) -> Option<bool> {
        Some(self.person.held(ids))
    }

    fn all(&self, parts: Vec<Option<bool>>) -> Option<bool> {
        if parts.contains(&Some(false)) {
            return Some(false);
        }
        (!parts.contains(&None)).then_some(true)
    }

    fn any(&self, parts: Vec<Option<bool>>) -> Option<bool> {
        if parts.contains(&Some(true)) {
            return Some(true);
        }
        (!parts.contains(&None)).then_some(false)
    }

    fn not(&self, part: Option<bool>) -> Option<bool> {
        part.map(|part| !part)
    }
}

fn day_of(value: &FactValue) -> Option<Date> {
    match value {
        FactValue::Day(day) => Some(*day),
        _ => None,
    }
}

impl Careless<'_> {
    fn values_of(&self, asked: &Asked<'_>) -> Vec<&FactValue> {
        let known = self.person.known.iter().filter(|known| {
            let is_about_it = asked.about.is_none() || known.about == asked.about;
            known.field == asked.field.name && is_about_it
        });
        known.map(|known| &known.value).collect()
    }

    fn holds(&self, text: &str, asks: &RuleTest) -> bool {
        let text = self.form(text);
        match asks {
            RuleTest::Is(wanted) => text == self.form(wanted),
            RuleTest::IsOneOf(wanted) => wanted.iter().any(|one| text == self.form(one)),
            RuleTest::Contains(part) => self.finds(&text, part, "%"),
            RuleTest::StartsWith(part) => self.finds(&text, part, ""),
            _ => false,
        }
    }

    /// The form in which this query compares texts.
    fn form(&self, text: &str) -> String {
        let one_space = |text: String| text.split_whitespace().collect::<Vec<&str>>().join(" ");
        match self.mistake {
            Mistake::FoldsLettersAlone => text.to_lowercase(),
            Mistake::FoldsLettersAndSpaces => one_space(text.to_lowercase()),
            Mistake::FoldsAccentsAlone => one_space(text.nfc().collect::<String>().to_lowercase()),
            _ => compared(text),
        }
    }

    /// Looks for a part with `LIKE`. `before` is what may stand before it.
    fn finds(&self, text: &str, part: &str, before: &str) -> bool {
        let part = if self.mistake == Mistake::TrimsParts {
            compared(part)
        } else {
            compared_part(part)
        };
        let wildcards = |text: &str| text.replace('%', "\\%").replace('_', "\\_");
        let escaped = wildcards(&part.replace('\\', "\\\\"));
        let escaped = match self.mistake {
            Mistake::LooksForTheEscape => return text.contains(&escaped),
            Mistake::EscapesNothing => part,
            Mistake::ForgetsTheBackslash => wildcards(&part),
            _ => escaped,
        };
        let pattern: Vec<char> = format!("{before}{escaped}%").chars().collect();
        let text: Vec<char> = text.chars().collect();
        is_like(&text, &pattern)
    }
}

/// `text LIKE pattern` with a backslash as the sign that escapes.
fn is_like(text: &[char], pattern: &[char]) -> bool {
    let begins_with = |sign: &char| text.first() == Some(sign);
    match pattern {
        [] => text.is_empty(),
        ['%', rest @ ..] => (0..=text.len()).any(|from| is_like(&text[from..], rest)),
        ['_', rest @ ..] => !text.is_empty() && is_like(&text[1..], rest),
        ['\\', sign, rest @ ..] | [sign, rest @ ..] => {
            begins_with(sign) && is_like(&text[1..], rest)
        }
    }
}

/// How many rules of the file this mistake answers differently.
fn noticed(file: &File, fields: &Fields, mistake: Mistake) -> usize {
    let differs = |rule: &Rule, people: &[String]| {
        let checked = check(rule, fields).expect("a right rule");
        let answered = checked.answered(&Held::default());
        let answered = answered.expect("a rule without a field of a module");
        file.people.iter().any(|person| {
            let known = file.known(person);
            let careless = Careless {
                person: OnePerson {
                    ids: &[],
                    known: &known,
                    now: file.now,
                },
                mistake,
            };
            let fits = answered.ask(&careless).unwrap_or(false);
            fits != people.contains(&person.name)
        })
    };
    let cases = file.cases.iter();
    cases
        .filter(|case| differs(&case.rule, &case.people))
        .count()
}

#[test]
fn every_mistake_gets_a_rule_wrong() {
    let file = File::read();
    let fields = file.fields();
    assert_eq!(noticed(&file, &fields, Mistake::None), 0, "without one");
    let unnoticed = EVERY_MISTAKE.into_iter();
    let unnoticed: Vec<Mistake> = unnoticed
        .filter(|mistake| noticed(&file, &fields, *mistake) == 0)
        .collect();
    assert_eq!(unnoticed, [] as [Mistake; 0]);
}
