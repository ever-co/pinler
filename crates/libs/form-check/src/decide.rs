// SPDX-License-Identifier: Apache-2.0
//! The one decision about an answer.

use std::collections::BTreeMap;

use ever_pinler_core::language::Language;
use ever_pinler_people_api::{NoAddress, WrittenAddress};
use ever_pinler_text_rules::address::{is_email, is_web_address};
use time::Date;
use time::format_description::BorrowedFormatItem;
use time::macros::format_description;

use crate::amount::Amount;
use crate::clean;
use crate::countries::is_country;
use crate::fault::Fault;
use crate::field::{Choice, ChoiceId, Field, FieldId, HiddenValue, Kind, ShowWhen};
use crate::sent::{self, Given, Sent};
use crate::value::Value;
use crate::{ADDRESS_LENGTH, ANSWER_BYTES, LINE_LENGTH, PHONE_LENGTH, TEXT_LENGTH};

const DAY: &[BorrowedFormatItem<'_>] = format_description!("[year]-[month]-[day]");
const FEWEST_DIGITS: usize = 3;

/// What becomes of an answer.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Decision {
    /// What was taken, by field. A field that was left empty has no value, a tick that was not set is `false`.
    pub values: BTreeMap<FieldId, Value>,
    /// What is wrong, in the order of the form. With one entry nothing is kept.
    pub wrong: Vec<Wrong>,
    /// The names that were sent for no field, or for one that was not shown. Their values are thrown away.
    pub dropped: Vec<String>,
}

/// What is wrong at one field.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Wrong {
    /// The field.
    pub field: FieldId,
    /// What is wrong there.
    pub fault: Fault,
}

impl Decision {
    /// Whether the answer can be kept.
    #[must_use]
    pub fn is_taken(&self) -> bool {
        self.wrong.is_empty()
    }

    /// What is wrong at this field.
    #[must_use]
    pub fn fault_at(&self, field: &FieldId) -> Option<Fault> {
        let found = self.wrong.iter().find(|one| one.field == *field)?;
        Some(found.fault)
    }

    fn shows(&self, when: Option<&ShowWhen>) -> bool {
        let Some(when) = when else {
            return true;
        };
        let value = self.values.get(&when.field);
        match &when.choice {
            Some(choice) => value.is_some_and(|value| value.has(choice)),
            None => value.is_some_and(Value::is_yes),
        }
    }

    fn refuse(&mut self, field: &Field, fault: Fault) {
        self.wrong.push(Wrong {
            field: field.id.clone(),
            fault,
        });
    }
}

/// Looks at what was sent for the fields of a form, in the language of the page. A number is read the way that language
/// writes it.
#[must_use]
pub fn decide(fields: &[Field], sent: &Sent, language: &Language) -> Decision {
    let mut decision = Decision::default();
    for field in fields {
        if !decision.shows(field.show_when.as_ref()) {
            continue;
        }
        match read(field, sent.get(field.id.as_str()), language) {
            Ok(Some(value)) => {
                decision.values.insert(field.id.clone(), value);
            }
            Ok(None) => {}
            Err(fault) => decision.refuse(field, fault),
        }
    }
    decision.dropped = dropped(&decision, sent);
    refuse_too_much(fields, &mut decision);
    decision
}

fn dropped(decision: &Decision, sent: &Sent) -> Vec<String> {
    let is_wrong = |name: &str| decision.wrong.iter().any(|one| one.field.as_str() == name);
    let is_used = |name: &&str| decision.values.contains_key(*name) || is_wrong(name);
    let is_empty = |name: &&str| sent.get(name).is_none_or(is_nothing);
    let names = sent
        .names()
        .filter(|name| !is_used(name) && !is_empty(name));
    names.map(str::to_owned).collect()
}

/// Every value has its own limit, and together they have one more.
fn refuse_too_much(fields: &[Field], decision: &mut Decision) {
    let sizes = decision.values.values().map(Value::bytes);
    if sizes.sum::<usize>() <= ANSWER_BYTES {
        return;
    }
    let size = |field: &&Field| decision.values.get(&field.id).map_or(0, Value::bytes);
    let Some(largest) = fields.iter().max_by_key(size) else {
        return;
    };
    if decision.fault_at(&largest.id).is_none() {
        decision.refuse(largest, Fault::TooLarge);
    }
}

fn is_nothing(given: &Given) -> bool {
    given.text().is_some_and(|text| clean::is_empty(&text))
}

type Read = Result<Option<Value>, Fault>;

fn read(field: &Field, given: Option<&Given>, language: &Language) -> Read {
    let nothing = Given::Texts(Vec::new());
    let given = given.unwrap_or(&nothing);
    match &field.kind {
        Kind::ChooseOne { choices } => return one_choice(field, given, choices),
        Kind::ChooseSeveral { choices, at_most } => {
            return several_choices(field, given, choices, *at_most);
        }
        Kind::YesNo | Kind::News { .. } => return tick(field, given),
        Kind::Hidden { value } => return hidden(given, value),
        _ => {}
    }
    let typed = given.text().ok_or(Fault::Odd)?;
    let text = match field.kind {
        Kind::LongText => clean::text(&typed),
        _ => clean::line(&typed),
    };
    if text.is_empty() {
        let fault = if field.kind == Kind::Country {
            Fault::NeededChoice
        } else {
            Fault::Needed
        };
        return needed(field, fault);
    }
    let value = match &field.kind {
        Kind::Number { least, most } => number(given, &text, language, *least, *most)?,
        Kind::Day { from, until } => day(&text, *from, *until)?,
        Kind::Email => email(text)?,
        Kind::WebAddress => web_address(text)?,
        Kind::Phone => phone(text)?,
        Kind::Country => country(&text)?,
        Kind::LongText => at_most(text, TEXT_LENGTH)?,
        _ => at_most(text, LINE_LENGTH)?,
    };
    Ok(Some(value))
}

fn needed(field: &Field, fault: Fault) -> Read {
    if field.needed { Err(fault) } else { Ok(None) }
}

fn at_most(text: String, most: usize) -> Result<Value, Fault> {
    let now = text.chars().count();
    if now > most {
        return Err(Fault::TooLong { most, now });
    }
    Ok(Value::Text(text))
}

fn email(text: String) -> Result<Value, Fault> {
    match WrittenAddress(text.clone()).read() {
        Err(NoAddress::OtherLettersBeforeAt) => Err(Fault::EmailLetters),
        Ok(address) if is_email(address.as_str()) => Ok(Value::Text(text)),
        Ok(_) | Err(NoAddress::NotOne) => Err(Fault::Email),
    }
}

fn web_address(text: String) -> Result<Value, Fault> {
    let has_host = text.split_once("://").is_some_and(|(_, rest)| {
        let host = rest.split(['/', '?', '#']).next().unwrap_or_default();
        !host.contains('@')
    });
    if !has_host || !is_web_address(&text, &["https", "http"]) {
        return Err(Fault::WebAddress);
    }
    at_most(text, ADDRESS_LENGTH)
}

/// The signs people put between the digits are taken as well. What was typed stays.
fn phone(text: String) -> Result<Value, Fault> {
    let digits = clean::digits(&text);
    let is_sign = |sign: char| sign.is_ascii_digit() || " +-./()\u{a0}".contains(sign);
    let count = digits.chars().filter(char::is_ascii_digit).count();
    if count < FEWEST_DIGITS || !digits.chars().all(is_sign) {
        return Err(Fault::Phone);
    }
    at_most(text, PHONE_LENGTH)
}

fn country(text: &str) -> Result<Value, Fault> {
    let code = text.to_ascii_uppercase();
    if is_country(&code) {
        Ok(Value::Text(code))
    } else {
        Err(Fault::Country)
    }
}

fn number(
    given: &Given,
    text: &str,
    language: &Language,
    least: Option<Amount>,
    most: Option<Amount>,
) -> Result<Value, Fault> {
    let read = match given {
        Given::Number(number) => Amount::read_number(*number),
        _ => Amount::typed(text, language),
    };
    let number = read.ok_or(Fault::Number)?;
    if let Some(least) = least.filter(|least| number < *least) {
        return Err(Fault::NumberLow(least));
    }
    if let Some(most) = most.filter(|most| number > *most) {
        return Err(Fault::NumberHigh(most));
    }
    Ok(Value::Number(number))
}

fn day(text: &str, from: Option<Date>, until: Option<Date>) -> Result<Value, Fault> {
    let text = clean::digits(text);
    let day = Date::parse(&text, DAY).map_err(|_| Fault::Day)?;
    if let Some(from) = from.filter(|from| day < *from) {
        return Err(Fault::DayEarly(from));
    }
    if let Some(until) = until.filter(|until| day > *until) {
        return Err(Fault::DayLate(until));
    }
    Ok(Value::Text(text))
}

fn choice_of(choices: &[Choice], text: &str) -> Result<ChoiceId, Fault> {
    let found = choices.iter().find(|one| one.id.as_str() == text);
    found.map(|one| one.id.clone()).ok_or(Fault::Choice)
}

fn one_choice(field: &Field, given: &Given, choices: &[Choice]) -> Read {
    let Given::Texts(texts) = given else {
        let text = given.text().ok_or(Fault::Odd)?;
        return Ok(Some(Value::Text(choice_of(choices, &text)?.into())));
    };
    let mut taken = texts.iter().filter(|text| !clean::is_empty(text));
    match (taken.next(), taken.next()) {
        (None, _) => needed(field, Fault::NeededChoice),
        (Some(one), None) => Ok(Some(Value::Text(choice_of(choices, one)?.into()))),
        (Some(_), Some(_)) => Err(Fault::TooMany(1)),
    }
}

fn several_choices(field: &Field, given: &Given, choices: &[Choice], at_most: Option<u8>) -> Read {
    let texts = match given {
        Given::Texts(texts) => texts.clone(),
        other => vec![other.text().ok_or(Fault::Odd)?],
    };
    let sent = texts.iter().filter(|text| !clean::is_empty(text));
    let sent: Vec<ChoiceId> = sent
        .map(|text| choice_of(choices, text))
        .collect::<Result<_, _>>()?;
    let ids = choices.iter().map(|choice| &choice.id);
    let taken: Vec<ChoiceId> = ids.filter(|id| sent.contains(id)).cloned().collect();
    if taken.is_empty() {
        return needed(field, Fault::NeededChoice);
    }
    if let Some(most) = at_most.filter(|most| taken.len() > usize::from(*most)) {
        return Err(Fault::TooMany(most));
    }
    Ok(Some(Value::Several(taken)))
}

fn tick(field: &Field, given: &Given) -> Read {
    let text = given.text().ok_or(Fault::Odd)?;
    let is_set = sent::tick(&text).ok_or(Fault::Choice)?;
    if field.needed && !is_set {
        return Err(Fault::NeededTick);
    }
    Ok(Some(Value::Tick(is_set)))
}

fn hidden(given: &Given, value: &HiddenValue) -> Read {
    let text = clean::line(&given.text().ok_or(Fault::Odd)?);
    match value {
        HiddenValue::Fixed(fixed) if text.is_empty() || text == clean::line(fixed) => {
            Ok(Some(Value::Text(fixed.clone())))
        }
        HiddenValue::Fixed(_) => Err(Fault::Changed),
        HiddenValue::FromAddress(_) if text.is_empty() => Ok(None),
        // Nobody who fills in the form can shorten it, so it is cut.
        HiddenValue::FromAddress(_) => {
            Ok(Some(Value::Text(text.chars().take(LINE_LENGTH).collect())))
        }
    }
}
