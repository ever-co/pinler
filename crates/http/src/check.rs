// SPDX-License-Identifier: Apache-2.0
//! Checks a value against the rules of its type and collects everything that is wrong, in the sentences people and
//! programs know.

use ever_pinler_core::problem::{FieldProblem, Problem};
use ever_pinler_text_rules::characters::trim;
use serde_json::{Map, Value};
use uuid::Uuid;

use crate::rules::Rules;

/// The member of a schema that holds the one sentence for every mistake in its value.
pub(crate) const MESSAGE: &str = "x-message";
/// The members of the schema of a list that hold the sentence for too few and for too many entries. The mistakes inside
/// the entries keep their own.
pub(crate) const TOO_FEW: &str = "x-too-few";
pub(crate) const TOO_MANY: &str = "x-too-many";
/// The member of a schema that asks for the spaces around a text to be taken away before it is checked.
pub(crate) const TRIM: &str = "x-trim";
/// The member of a schema that takes a text with nothing in it for null.
pub(crate) const BLANK_IS_NULL: &str = "x-blank-is-null";
/// The member of a schema whose null is a mistake. Elsewhere null in a member that may be absent counts as left out.
pub(crate) const REFUSES_NULL: &str = "x-refuses-null";
/// The member of a schema of a value whose reader has sentences of its own: of a value after the question mark nothing
/// is checked, and of a value in a body only what it is, such as an object.
pub(crate) const AS_SENT: &str = "x-as-sent";

/// Where a value is, for the list of problems and for a sentence.
#[derive(Clone)]
struct Place {
    path: String,
    /// What a sentence calls it: its path, or "each value in ..." for an entry of a list.
    called: String,
    /// Whether it is an entry of a list.
    listed: bool,
}

impl Place {
    fn member(&self, name: &str) -> Self {
        let path = if self.path.is_empty() {
            name.to_owned()
        } else {
            format!("{}.{name}", self.path)
        };
        let called = path.clone();
        Self {
            path,
            called,
            listed: false,
        }
    }

    fn entry(&self, index: usize) -> Self {
        Self {
            path: format!("{}.{index}", self.path),
            called: format!("each value in {}", self.path),
            listed: true,
        }
    }
}

/// Checks a value and puts it into the form the type is read from: spaces taken away where the rules say so, `1.0` as
/// `1` for a whole number, and a member that is null where it may be absent left out.
pub(crate) fn check(rules: &Rules, value: &mut Value) -> Result<(), Problem> {
    let mut check = Check {
        rules,
        problems: Vec::new(),
    };
    let root = Place {
        path: String::new(),
        called: "the request body".to_owned(),
        listed: false,
    };
    check.value(&rules.root, value, &root);
    if check.problems.is_empty() {
        return Ok(());
    }
    Err(Problem::invalid(sentence(&check.problems), check.problems))
}

/// Every sentence once.
fn sentence(problems: &[FieldProblem]) -> String {
    let mut sentences: Vec<&str> = Vec::new();
    for problem in problems {
        if !sentences.contains(&problem.message.as_str()) {
            sentences.push(&problem.message);
        }
    }
    sentences.join(", ")
}

struct Check<'a> {
    rules: &'a Rules,
    problems: Vec<FieldProblem>,
}

impl Check<'_> {
    fn add(&mut self, at: &Place, rule: impl std::fmt::Display) {
        self.problems.push(FieldProblem {
            path: at.path.clone(),
            message: format!("{} {rule}", at.called),
        });
    }

    /// A problem in the words of the schema itself.
    fn say(&mut self, at: &Place, sentence: &str) {
        self.problems.push(FieldProblem {
            path: at.path.clone(),
            message: sentence.to_owned(),
        });
    }

    fn value(&mut self, schema: &Value, value: &mut Value, at: &Place) {
        let before = self.problems.len();
        if let Some(followed) = self.rules.follow(schema) {
            self.followed(followed, value, at);
            let own = schema.get(MESSAGE).or_else(|| followed.get(MESSAGE));
            let own = own.and_then(Value::as_str);
            if let Some(message) = own.filter(|_| self.problems.len() > before) {
                self.problems.truncate(before);
                self.say(at, message);
            }
        }
    }

    fn followed(&mut self, schema: &Value, value: &mut Value, at: &Place) {
        for part in list(schema, "allOf") {
            self.value(part, value, at);
        }
        let forms = [list(schema, "oneOf"), list(schema, "anyOf")].concat();
        if !forms.is_empty() {
            self.one_of(&forms, value, at);
        }
        let is_blank = value.as_str().is_some_and(|text| trim(text).is_empty());
        if is_blank && is_marked(schema, BLANK_IS_NULL) {
            *value = Value::Null;
        }
        if value.is_null() && types(schema).any(|one| one == "null") {
            return;
        }
        if !self.has_the_type(schema, value, at) || is_marked(schema, AS_SENT) {
            return;
        }
        self.listed_value(schema, value, at);
        match value {
            Value::String(text) => self.text(schema, text, at),
            Value::Number(_) => self.number(schema, value, at),
            Value::Array(entries) => self.entries(schema, entries, at),
            Value::Object(members) => self.members(schema, members, at),
            Value::Null | Value::Bool(_) => {}
        }
    }

    /// A value of one of several forms. The first that fits is taken; where none does, the one it names itself after is
    /// explained.
    fn one_of(&mut self, forms: &[&Value], value: &mut Value, at: &Place) {
        let mut explained: Option<Vec<FieldProblem>> = None;
        for form in forms {
            let mut tried = value.clone();
            let mut check = Check {
                rules: self.rules,
                problems: Vec::new(),
            };
            check.value(form, &mut tried, at);
            if check.problems.is_empty() {
                *value = tried;
                return;
            }
            if self.is_meant(form, value) {
                explained = Some(check.problems);
            }
        }
        match explained {
            Some(problems) => self.problems.extend(problems),
            None => self.add(at, "has none of the forms it may have"),
        }
    }

    /// Whether a value says that it wants to be of this form: it has the type, and every member with one possible value
    /// has that value.
    fn is_meant(&self, form: &Value, value: &Value) -> bool {
        let Some(form) = self.rules.follow(form) else {
            return false;
        };
        let inner = [list(form, "oneOf"), list(form, "anyOf")].concat();
        if !inner.is_empty() {
            return inner.into_iter().any(|form| self.is_meant(form, value));
        }
        let Some(members) = form.get("properties").and_then(Value::as_object) else {
            return types(form).any(|one| is_of_type(value, one));
        };
        members.iter().all(|(name, schema)| {
            let only = sole_value(schema);
            only.is_none_or(|only| value.get(name) == Some(only))
        })
    }

    fn has_the_type(&mut self, schema: &Value, value: &mut Value, at: &Place) -> bool {
        let mut wanted = types(schema).filter(|one| *one != "null").peekable();
        let Some(first) = wanted.peek().copied() else {
            let only_null = types(schema).next().is_some();
            if only_null {
                self.add(at, "must be null");
            }
            return !only_null;
        };
        for one in wanted {
            if one == "integer" {
                as_whole_number(value);
            }
            if is_of_type(value, one) {
                return true;
            }
        }
        let is_id = schema.get("format").and_then(Value::as_str) == Some("uuid");
        if !list(schema, "enum").is_empty() {
            self.listed_value(schema, value, at);
        } else if is_id {
            self.add(at, UUID_RULE);
        } else {
            self.add(at, type_rule(first));
        }
        false
    }

    fn listed_value(&mut self, schema: &Value, value: &Value, at: &Place) {
        if let Some(only) = sole_value(schema) {
            if only != value {
                self.add(at, format!("must be equal to {}", shown(only)));
            }
            return;
        }
        let allowed = list(schema, "enum");
        if allowed.is_empty() || allowed.contains(&value) {
            return;
        }
        let allowed: Vec<String> = allowed.into_iter().map(shown).collect();
        let allowed = allowed.join(", ");
        self.add(
            at,
            format!("must be one of the following values: {allowed}"),
        );
    }

    fn text(&mut self, schema: &Value, text: &mut String, at: &Place) {
        if is_marked(schema, TRIM) {
            *text = trim(text).to_owned();
        }
        self.length(schema, text, at);
        let pattern = schema.get("pattern").and_then(Value::as_str);
        if let Some(pattern) = pattern.filter(|pattern| !self.rules.fits(pattern, text)) {
            self.add(at, format!("must match /{pattern}/ regular expression"));
        }
        let format = schema.get("format").and_then(Value::as_str);
        if let Some(rule) = format.and_then(|format| format_rule(format, text)) {
            self.add(at, rule);
        }
    }

    fn length(&mut self, schema: &Value, text: &str, at: &Place) {
        let length = text.chars().count() as u64;
        let least = limit(schema, "minLength");
        let most = limit(schema, "maxLength");
        let is_short = least.is_some_and(|least| length < least);
        let is_long = most.is_some_and(|most| length > most);
        let longer = |least: u64| format!("must be longer than or equal to {least}");
        let shorter = |most: u64| format!("shorter than or equal to {most} characters");
        match (least, most) {
            // The sentence about an entry does not say which one it means, so it names both limits.
            (Some(least), Some(most)) if at.listed && (is_short || is_long) => {
                self.add(at, format!("{} and {}", longer(least), shorter(most)));
            }
            (Some(least), _) if is_short => self.add(at, format!("{} characters", longer(least))),
            (_, Some(most)) if is_long => self.add(at, format!("must be {}", shorter(most))),
            _ => {}
        }
    }

    fn number(&mut self, schema: &Value, value: &Value, at: &Place) {
        let number = value.as_f64().unwrap_or(f64::NAN);
        let bound = |name| Some((schema.get(name)?, schema.get(name)?.as_f64()?));
        if let Some((least, _)) = bound("minimum").filter(|(_, least)| number < *least) {
            self.add(at, format!("must not be less than {}", shown(least)));
        }
        if let Some((most, _)) = bound("maximum").filter(|(_, most)| number > *most) {
            self.add(at, format!("must not be greater than {}", shown(most)));
        }
        let is_small = schema.get("format").and_then(Value::as_str) == Some("int32");
        if is_small && bound("maximum").is_none() && number > f64::from(i32::MAX) {
            self.add(at, format!("must not be greater than {}", i32::MAX));
        }
        if let Some((least, _)) = bound("exclusiveMinimum").filter(|(_, least)| number <= *least) {
            self.add(at, format!("must be greater than {}", shown(least)));
        }
        if let Some((most, _)) = bound("exclusiveMaximum").filter(|(_, most)| number >= *most) {
            self.add(at, format!("must be less than {}", shown(most)));
        }
    }

    fn entries(&mut self, schema: &Value, entries: &mut [Value], at: &Place) {
        let count = entries.len() as u64;
        let own = |name: &str| schema.get(name).and_then(Value::as_str);
        if let Some(least) = limit(schema, "minItems").filter(|least| count < *least) {
            match own(TOO_FEW) {
                Some(sentence) => self.say(at, sentence),
                None => self.add(at, format!("must contain at least {least} elements")),
            }
        }
        if let Some(most) = limit(schema, "maxItems").filter(|most| count > *most) {
            match own(TOO_MANY) {
                Some(sentence) => self.say(at, sentence),
                None => self.add(at, format!("must contain no more than {most} elements")),
            }
            return;
        }
        if let Some(entry) = schema.get("items") {
            for (index, value) in entries.iter_mut().enumerate() {
                self.value(entry, value, &at.entry(index));
            }
        }
        let unique = schema.get("uniqueItems").and_then(Value::as_bool) == Some(true);
        let repeated = |(index, entry)| entries[..index].contains(entry);
        if unique && entries.iter().enumerate().any(repeated) {
            self.problems.push(FieldProblem {
                path: at.path.clone(),
                message: format!("All {}'s elements must be unique", at.called),
            });
        }
    }

    fn members(&mut self, schema: &Value, members: &mut Map<String, Value>, at: &Place) {
        let nothing = Map::new();
        let declared = schema.get("properties").and_then(Value::as_object);
        let declared = declared.unwrap_or(&nothing);
        let required = list(schema, "required");
        for (name, rule) in declared {
            let here = at.member(name);
            let is_required = required.iter().any(|one| *one == name);
            let is_null = members.get(name) == Some(&Value::Null);
            let may_be_absent = !is_required && !is_marked(rule, REFUSES_NULL);
            if is_null && may_be_absent && !self.takes_null(rule) {
                members.remove(name);
            }
            match members.get_mut(name) {
                Some(value) => self.value(rule, value, &here),
                None if is_required => self.missing(rule, &here),
                None => {}
            }
        }
        let others = schema.get("additionalProperties");
        for (name, value) in members.iter_mut() {
            if declared.contains_key(name) {
                continue;
            }
            match others {
                Some(Value::Bool(false)) => self.unknown(name, at),
                Some(rule) if rule.is_object() => self.value(rule, value, &at.member(name)),
                _ => {}
            }
        }
    }

    /// A value that is not there breaks the first rule of its schema: to be of its type.
    fn missing(&mut self, rule: &Value, at: &Place) {
        let before = self.problems.len();
        self.value(rule, &mut Value::Null, at);
        if self.problems.len() == before {
            self.add(at, "should not be null or undefined");
        }
    }

    fn unknown(&mut self, name: &str, at: &Place) {
        let here = at.member(name);
        let inside = here.path.strip_suffix(name).unwrap_or_default();
        self.problems.push(FieldProblem {
            message: format!("{inside}property {name} should not exist"),
            path: here.path,
        });
    }

    fn takes_null(&self, rule: &Value) -> bool {
        let Some(rule) = self.rules.follow(rule) else {
            return true;
        };
        let mut forms = list(rule, "oneOf").into_iter().chain(list(rule, "anyOf"));
        types(rule).any(|one| one == "null") || forms.any(|form| self.takes_null(form))
    }
}

/// Whether a schema carries a mark.
fn is_marked(schema: &Value, mark: &str) -> bool {
    schema.get(mark).and_then(Value::as_bool) == Some(true)
}

fn list<'a>(schema: &'a Value, name: &str) -> Vec<&'a Value> {
    let list = schema.get(name).and_then(Value::as_array);
    list.into_iter().flatten().collect()
}

fn limit(schema: &Value, name: &str) -> Option<u64> {
    schema.get(name)?.as_u64()
}

fn types(schema: &Value) -> impl Iterator<Item = &str> {
    let named = schema.get("type");
    let one = named.and_then(Value::as_str);
    let several = named.and_then(Value::as_array).into_iter().flatten();
    one.into_iter().chain(several.filter_map(Value::as_str))
}

fn sole_value(schema: &Value) -> Option<&Value> {
    let allowed = list(schema, "enum");
    let only = (allowed.len() == 1).then(|| allowed[0]);
    schema.get("const").or(only)
}

fn is_of_type(value: &Value, name: &str) -> bool {
    match name {
        "string" => value.is_string(),
        "integer" => value.is_i64() || value.is_u64(),
        "number" => value.is_number(),
        "boolean" => value.is_boolean(),
        "array" => value.is_array(),
        "object" => value.is_object(),
        "null" => value.is_null(),
        _ => true,
    }
}

fn type_rule(name: &str) -> &'static str {
    match name {
        "string" => "must be a string",
        "integer" => "must be an integer number",
        "number" => "must be a number conforming to the specified constraints",
        "boolean" => "must be a boolean value",
        "array" => "must be an array",
        _ => "must be an object",
    }
}

/// Other languages write a whole number as `1.0` or `1e3`.
fn as_whole_number(value: &mut Value) {
    let Some(number) = value.as_f64().filter(|_| value.is_f64()) else {
        return;
    };
    if number.fract() != 0.0 {
        return;
    }
    if let Ok(whole) = format!("{number:.0}").parse::<i64>() {
        *value = Value::from(whole);
    }
}

const UUID_RULE: &str = "must be a UUID";

fn format_rule(format: &str, text: &str) -> Option<&'static str> {
    let (fits, rule) = match format {
        "uuid" => (is_uuid(text), UUID_RULE),
        "email" => (is_email(text), "must be an email"),
        "uri" => (url::Url::parse(text).is_ok(), "must be a URL address"),
        _ => return None,
    };
    (!fits).then_some(rule)
}

/// With its hyphens. The type itself also reads other forms, which a client has no business sending.
fn is_uuid(text: &str) -> bool {
    text.len() == 36 && Uuid::try_parse(text).is_ok()
}

/// Whether a mail could have such an address. Only a mail that arrives proves more.
fn is_email(text: &str) -> bool {
    let Some((name, domain)) = text.rsplit_once('@') else {
        return false;
    };
    let sound = |part: &str| !part.is_empty() && !part.contains(|one: char| one.is_whitespace());
    let quoted = name.len() > 2 && name.starts_with('"') && name.ends_with('"');
    let named = name.len() <= 64 && (quoted || sound(name) && !name.contains('@'));
    let labels = domain.split('.');
    named && text.len() <= 254 && labels.clone().count() > 1 && labels.clone().all(sound)
}

fn shown(value: &Value) -> String {
    value
        .as_str()
        .map_or_else(|| value.to_string(), str::to_owned)
}
