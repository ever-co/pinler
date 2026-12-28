// SPDX-License-Identifier: Apache-2.0
//! One project never learns what another one knows.
//!
//! Two worlds are the same, except that in one of them another project knows the same people and companies. Every
//! operation of this module runs in both. The answers, the events, the audit entries, the jobs and the statements have to be
//! the same once the ids are numbered in the order they appear.
//!
//! A new operation is missing in the script until somebody adds it, and the test says so. And each way in which something
//! could show is planted once, so that a comparison that no longer sees it fails as well.

use std::collections::{BTreeMap, BTreeSet};

use ever_pinler_core::id::{IdGenerator as _, SystemIds};
use ever_pinler_core::scope::TenantScope;
use ever_pinler_db::testing::Sent;

use super::*;
use crate::known::tests::counted;
use crate::same::compare::compare;

/// One call of the script. `{ximena}` in a parameter or a body is the id that was kept under this name.
struct Step {
    operation: &'static str,
    parameters: &'static [(&'static str, &'static str)],
    body: Value,
    /// A name for an id of the answer, and where it stands there.
    keeps: &'static [(&'static str, &'static str)],
    /// Whether the project is compared before it.
    after_a_night: bool,
}

const fn step(
    operation: &'static str,
    parameters: &'static [(&'static str, &'static str)],
    body: Value,
) -> Step {
    Step {
        operation,
        parameters,
        body,
        keeps: &[],
        after_a_night: false,
    }
}

impl Step {
    const fn keeps(mut self, keeps: &'static [(&'static str, &'static str)]) -> Self {
        self.keeps = keeps;
        self
    }

    const fn after_a_night(mut self) -> Self {
        self.after_a_night = true;
        self
    }
}

const XIMENA: &[(&str, &str)] = &[("personId", "{ximena}")];
const MIA: &[(&str, &str)] = &[("personId", "{mia}")];
const BIRCH: &[(&str, &str)] = &[("companyId", "{birch}")];

fn first_people() -> Vec<Step> {
    let customer = json!({ "basis": "customer" });
    let page = json!({ "basis": "business-contact", "place": "https://boats.example.com/team" });
    let ximena = json!({
        "address": "ximena@boats.example.com",
        "firstName": "Ximena",
        "company": "Example Boats",
        "source": page,
    });
    let ada = json!({
        "login": {
            "host": "code.example.com",
            "name": "ada",
            "link": "https://code.example.com/ada",
        },
        "source": { "basis": "business-contact", "place": "https://code.example.com/ada" },
    });
    vec![
        step("addPerson", &[], ximena.clone())
            .keeps(&[("ximena", "/person/id"), ("source", "/sources/0/id")]),
        step("addPerson", &[], ximena),
        // The only one the other project never knows.
        step(
            "addPerson",
            &[],
            json!({ "address": "eva@example.com", "source": customer }),
        ),
        step(
            "addPerson",
            &[],
            json!({ "address": "mia@example.com", "source": customer }),
        )
        .keeps(&[("mia", "/person/id")]),
        step("addPerson", &[], ada).keeps(&[("ada", "/person/id")]),
        step("findPeople", &[], json!({})),
        step(
            "findPeople",
            &[],
            json!({ "search": "boats", "sort": "name" }),
        ),
        step("findPeople", &[], json!({ "limit": 1 })).keeps(&[("next", "/next")]),
        step("findPeople", &[], json!({ "limit": 1, "after": "{next}" })),
        step("getPeopleNumbers", &[], Value::Null),
        step("getPerson", XIMENA, Value::Null),
        // Somebody only the other project knows, or an id that never was.
        step("getPerson", &[("personId", "{stranger}")], Value::Null),
        step(
            "updatePerson",
            XIMENA,
            json!({ "phone": "555 0100", "country": "ES" }),
        ),
        // The other project knows somebody of this address.
        step(
            "updatePerson",
            MIA,
            json!({ "address": "zoe@example.com", "source": { "basis": "customer" } }),
        ),
        step(
            "addPersonSource",
            XIMENA,
            json!({ "source": { "basis": "customer" } }),
        ),
        step(
            "strikePersonSource",
            &[("sourceId", "{source}")],
            json!({ "why": "The page is gone" }),
        ),
    ]
}

fn duplicates() -> Vec<Step> {
    const PAIR: &[(&str, &str)] = &[("pairId", "{pair}")];
    let news = json!({
        "address": "ximena+news@boats.example.com",
        "source": { "basis": "customer" },
    });
    vec![
        step("addPerson", &[], news).keeps(&[("news", "/person/id")]),
        step("listDuplicates", &[], Value::Null)
            .after_a_night()
            .keeps(&[("pair", "/pairs/0/id")]),
        step("keepApart", PAIR, Value::Null),
        step("listDuplicates", &[], Value::Null).after_a_night(),
    ]
}

fn merges() -> Vec<Step> {
    const NEWS: &[(&str, &str)] = &[("personId", "{news}")];
    const MERGE: &[(&str, &str)] = &[("mergeId", "{merge}")];
    let two = json!({ "stays": "{ximena}", "goes": "{news}" });
    let of_a_stranger = json!({ "stays": "{ximena}", "goes": "{stranger}" });
    vec![
        step("previewMerge", &[], two.clone()),
        step("previewMerge", &[], of_a_stranger),
        step("mergePeople", &[], two).keeps(&[("merge", "/merge/id")]),
        step("getPerson", NEWS, Value::Null),
        step("listMerges", &[], Value::Null),
        step("undoMerge", MERGE, Value::Null),
        step("getPerson", NEWS, Value::Null),
        step("listMerges", &[], Value::Null),
    ]
}

fn tags_notes_and_fields() -> Vec<Step> {
    const NOTE: &[(&str, &str)] = &[("noteId", "{note}")];
    const TAG: &[(&str, &str)] = &[("tagId", "{tag}")];
    const FIELD: &[(&str, &str)] = &[("field", "plan")];
    let facts = json!({ "facts": [
        { "name": "people.own-plan", "value": "Team" },
        { "name": "people.role", "value": "Buyer" },
    ] });
    vec![
        step("setPersonTags", XIMENA, json!({ "tags": ["Press"] })),
        step("listPeopleTags", &[], Value::Null).keeps(&[("tag", "/0/id")]),
        step("updatePeopleTag", TAG, json!({ "name": "News" })),
        step(
            "addPersonNote",
            XIMENA,
            json!({ "text": "Asked for a plan two teams share" }),
        )
        .keeps(&[("note", "/id")]),
        step("listPersonNotes", XIMENA, Value::Null),
        step(
            "updateNote",
            NOTE,
            json!({ "text": "Wants a plan for two teams" }),
        ),
        step("removeNote", NOTE, Value::Null),
        step(
            "addPeopleField",
            &[],
            json!({ "label": "Plan", "kind": "text" }),
        ),
        step("savePersonFacts", XIMENA, facts),
        step("listPersonFacts", XIMENA, Value::Null),
        step("listPeopleFields", &[], Value::Null),
        step("updatePeopleField", FIELD, json!({ "label": "Their plan" })),
        step("removePeopleField", FIELD, Value::Null),
        step("removePeopleTag", TAG, Value::Null),
    ]
}

fn companies_and_positions() -> Vec<Step> {
    let birch = json!({ "name": "Birch Boats", "site": "birch.example.com" });
    let positions = json!({
        "present": { "company": { "id": "{birch}" }, "role": "Buyer", "from": "2025-01-01" },
        "earlier": [{ "company": { "name": "Cedar Tools" }, "to": "2024-12-31" }],
    });
    let relations = json!({
        "looksAfter": ["The booking page"],
        "introducedBy": [{ "personId": "{mia}" }],
    });
    let of_a_stranger = json!({ "looksAfter": [], "introducedBy": [{ "personId": "{stranger}" }] });
    vec![
        step("addCompany", &[], birch).keeps(&[("birch", "/company/id")]),
        step("addCompany", &[], json!({ "name": "Cedar Tools" })),
        step("findCompanies", &[], json!({ "sort": "name" })),
        step("getCompany", BIRCH, Value::Null),
        step(
            "getCompany",
            &[("companyId", "{their-company}")],
            Value::Null,
        ),
        step(
            "updateCompany",
            BIRCH,
            json!({ "country": "DE", "size": "11-50" }),
        ),
        step(
            "updateCompany",
            BIRCH,
            json!({ "belongsTo": "{their-company}" }),
        ),
        step(
            "saveCompanyFacts",
            BIRCH,
            json!({ "technologies": { "add": ["PostgreSQL"] } }),
        ),
        step("setCompanyTags", BIRCH, json!({ "tags": ["Partner"] })),
        step(
            "addCompanyNote",
            BIRCH,
            json!({ "text": "They build ferries" }),
        ),
        step("listCompanyNotes", BIRCH, Value::Null),
        step("savePersonPositions", XIMENA, positions),
        step("savePersonRelations", XIMENA, relations),
        step("savePersonRelations", XIMENA, of_a_stranger),
        step("getPerson", XIMENA, Value::Null),
        step("getPerson", MIA, Value::Null),
        step("getCompany", BIRCH, Value::Null),
    ]
}

fn script() -> Vec<Step> {
    let mut script = first_people();
    script.extend(duplicates());
    script.extend(tags_notes_and_fields());
    script.extend(companies_and_positions());
    script.extend(merges());
    script
}

/// Where each operation of the module is.
fn operations() -> BTreeMap<String, (Method, String)> {
    let (_, document, _) = PeopleModule.router().into_parts();
    let document = serde_json::to_value(&document).expect("a document");
    let mut operations = BTreeMap::new();
    for (path, item) in document["paths"].as_object().expect("paths") {
        for (method, operation) in item.as_object().expect("operations") {
            let Some(id) = operation["operationId"].as_str() else {
                continue;
            };
            let method = method.to_uppercase().parse().expect("a method");
            operations.insert(id.to_owned(), (method, path.clone()));
        }
    }
    operations
}

/// Everything that came of one step.
#[derive(Debug, Clone)]
struct Seen {
    operation: &'static str,
    /// The body that was sent.
    asked: Value,
    parts: BTreeMap<&'static str, Value>,
}

/// What the other project knows, as it reads it itself. Nothing in the world where it knows nobody.
#[derive(Debug, Clone)]
struct Abroad {
    people: Vec<Value>,
    tags: Vec<Value>,
    fields: Vec<Value>,
    companies: Vec<Value>,
}

struct World {
    server: Server,
    sent: Sent,
    kept: BTreeMap<&'static str, String>,
    counts: [usize; 3],
}

/// The debug form of what cannot be written as JSON, as text. It holds every field.
fn as_text<T: std::fmt::Debug>(all: &[T], before: &mut usize) -> Value {
    let new = all.iter().skip(*before).map(|one| format!("{one:?}"));
    let new = new.collect();
    *before = all.len();
    new
}

impl World {
    async fn new() -> Self {
        let (database, host, sent) = counted().await;
        let mut world = Self {
            server: with_projects(database, host),
            sent,
            kept: BTreeMap::new(),
            counts: [0; 3],
        };
        // Ids that never were, until the other project has some.
        for (name, id) in [("stranger", 0x5AA1), ("their-company", 0x5AA2)] {
            let id = Uuid::from_u128(id).to_string();
            world.kept.insert(name, id);
        }
        // The first person of a workspace makes its key. So the other project knows somebody in both worlds.
        let kim = json!({ "host": "code.example.com", "name": "kim", "link": "https://code.example.com/kim" });
        let kim = json!({ "login": kim, "source": { "basis": "customer" } });
        let kim = world.server.add(TOOLS, kim).await;
        world.kept.insert("kim", id_of(&kim).to_owned());
        world
    }

    /// Another project of the workspace knows everybody the script is about, and says other things about them.
    async fn the_other_project_knows_them(&mut self) {
        let add = async |person: Value| self.server.add(TOOLS, person).await;
        let customer = json!({ "basis": "customer" });
        let ximena = json!({
            "address": "ximena@boats.example.com", "firstName": "Agnes", "company": "Oak Tools",
            "country": "PT", "source": customer,
        });
        let ximena = add(ximena).await;
        add(json!({ "address": "mia@example.com", "firstName": "Maria", "source": customer }))
            .await;
        let login = json!({
            "host": "code.example.com", "name": "ada", "link": "https://code.example.com/ada",
        });
        add(json!({ "login": login, "firstName": "Adele", "source": customer })).await;
        add(json!({ "address": "zoe@example.com", "source": customer })).await;
        // Nobody of the script ever has this address, so their id leads nowhere there.
        let noa = json!({ "address": "noa@example.com", "source": customer });
        let noa = add(noa).await;
        let at = |rest: &str| of(TOOLS, &format!("/{}{rest}", id_of(&ximena)));
        let say = async |method: Method, path: String, body: Value| {
            let answer = self.server.ask(&editor(), method, &path, Some(body)).await;
            assert!(answer.0.is_success(), "{}", answer.1);
        };
        say(
            Method::PUT,
            at("/tags"),
            json!({ "tags": ["Press", "VIP"] }),
        )
        .await;
        say(
            Method::POST,
            at("/notes"),
            json!({ "text": "Never answers" }),
        )
        .await;
        let field = json!({ "label": "Budget", "kind": "text" });
        say(Method::POST, of(TOOLS, "/fields"), field).await;
        let birch = json!({ "name": "Birch Boats", "site": "birch.example.com" });
        let birch = self.server.add_company(TOOLS, birch).await;
        let birch = of_companies(TOOLS, &format!("/{}/facts", company_of(&birch)));
        let uses = json!({ "technologies": { "add": ["MySQL"] } });
        say(Method::PUT, birch, uses).await;
        let cedar = json!({ "name": "Cedar Tools" });
        let cedar = self.server.add_company(TOOLS, cedar).await;
        self.kept.insert("stranger", id_of(&noa).to_owned());
        let company = company_of(&cedar).to_owned();
        self.kept.insert("their-company", company);
    }

    async fn abroad(&self) -> Abroad {
        let list = |answer: Value| answer.as_array().cloned().expect("a list");
        let find = async |path: String, name: &str| {
            let (_, page) = self.server.post(&path, json!({})).await;
            list(page[name].clone())
        };
        let mut people = find(of(TOOLS, "/search"), "people").await;
        people.retain(|one| one["id"].as_str() != self.kept.get("kim").map(String::as_str));
        Abroad {
            people,
            tags: list(self.server.get(&of(TOOLS, "/tags")).await),
            fields: list(self.server.get(&of(TOOLS, "/fields")).await),
            companies: find(of_companies(TOOLS, "/search"), "companies").await,
        }
    }

    fn filled(&self, text: &str) -> String {
        let mut text = text.to_owned();
        for (name, id) in &self.kept {
            text = text.replace(&format!("{{{name}}}"), id);
        }
        text
    }

    async fn take(&mut self, step: Step, at: &(Method, String)) -> Seen {
        let mut path = at.1.replace("{id}", &BOATS.to_string());
        for (name, value) in step.parameters {
            path = path.replace(&format!("{{{name}}}"), &self.filled(value));
        }
        let body: Value = self.filled(&step.body.to_string()).parse().expect("JSON");
        let asked = (!body.is_null()).then(|| body.clone());
        self.news();
        if step.after_a_night {
            self.server.later(Duration::DAY);
            // The clock that asks for this works for every project of the workspace, so what it sends says how many there
            // are. Nobody who asks here sees that.
            let cx = self.server.host.context(&PeopleModule);
            let scope = TenantScope::for_workspace(two_workspaces()[0].id);
            let done = compare(&cx, &scope, ProjectId::from(BOATS)).await;
            done.expect("compared");
        }
        let answer = self.server.ask(&editor(), at.0.clone(), &path, asked).await;
        let (status, answer) = answer;
        for (name, place) in step.keeps {
            let id = answer.pointer(place).and_then(Value::as_str);
            let id = id.unwrap_or_else(|| {
                panic!("{} gave no {name}: {body} got {answer}", step.operation)
            });
            self.kept.insert(name, id.to_owned());
        }
        let mut parts = self.news();
        parts.insert("status", json!(status.as_u16()));
        parts.insert("answer", answer);
        self.server.later(Duration::SECOND);
        Seen {
            operation: step.operation,
            asked: body,
            parts,
        }
    }

    /// What was sent, told and written down since the last time.
    fn news(&mut self) -> BTreeMap<&'static str, Value> {
        let host = &self.server.host;
        let [events, audit, jobs] = &mut self.counts;
        BTreeMap::from([
            ("events", as_text(&host.events(), events)),
            ("audit", as_text(&host.audit(), audit)),
            ("jobs", as_text(&host.jobs(), jobs)),
            ("statements", json!(self.sent.take())),
        ])
    }

    async fn play(mut self, known: bool) -> (Vec<Seen>, Abroad) {
        if known {
            self.the_other_project_knows_them().await;
        }
        let abroad = self.abroad().await;
        self.server.later(Duration::DAY);
        let operations = operations();
        let mut seen = Vec::new();
        for step in script() {
            let at = operations.get(step.operation);
            let at = at.unwrap_or_else(|| panic!("{} is no operation", step.operation));
            seen.push(self.take(step, at).await);
        }
        (seen, abroad)
    }
}

/// Gives each id a number, in the order they appear.
#[derive(Default)]
struct Numbered(BTreeMap<Uuid, usize>);

impl Numbered {
    fn text(&mut self, text: &str) -> String {
        let mut plain = String::new();
        let mut rest = text;
        while let Some(first) = rest.chars().next() {
            let id = rest.get(..36).and_then(|id| Uuid::try_parse(id).ok());
            if let Some(id) = id {
                let next = self.0.len();
                let number = *self.0.entry(id).or_insert(next);
                plain.extend(["#", &number.to_string()]);
                rest = rest.get(36..).unwrap_or_default();
            } else {
                plain.push(first);
                rest = rest.get(first.len_utf8()..).unwrap_or_default();
            }
        }
        plain
    }

    fn value(&mut self, value: &Value) -> Value {
        match value {
            Value::String(text) => Value::String(self.text(text)),
            Value::Array(all) => all.iter().map(|one| self.value(one)).collect(),
            Value::Object(all) => {
                let all = all.iter();
                let all = all.map(|(name, one)| (name.clone(), self.value(one)));
                Value::Object(all.collect())
            }
            other => other.clone(),
        }
    }
}

/// Words that say who somebody of the script is.
const WHO: [&str; 10] = [
    "ximena",
    "agnes",
    "mia",
    "maria",
    "zoe",
    "noa",
    "example.com",
    "555 0100",
    "birch boats",
    "cedar tools",
];

/// Where two parts differ. Of two lists it is the first line that is not the same.
fn difference(one: &Value, other: &Value) -> String {
    let (Some(first), Some(second)) = (one.as_array(), other.as_array()) else {
        return format!("{one:#}\n{other:#}");
    };
    let same = first
        .iter()
        .zip(second)
        .take_while(|(one, other)| one == other);
    let line = same.count();
    let at = |list: &[Value]| {
        list.get(line)
            .map_or_else(|| "nothing".to_owned(), Value::to_string)
    };
    format!("line {line}\n{}\n{}", at(first), at(second))
}

/// The first thing that tells the two worlds apart, or that tells who somebody is where nobody may.
fn told(one: &[Seen], other: &[Seen]) -> Option<String> {
    let mut numbers = [Numbered::default(), Numbered::default()];
    for (place, (here, there)) in one.iter().zip(other).enumerate() {
        let at = format!("step {place}, {}", here.operation);
        let person = here.parts["answer"].pointer("/person/id");
        let person = person.and_then(Value::as_str).map(Uuid::try_parse);
        if let Some(Ok(id)) = person
            && id.get_version_num() != 4
        {
            return Some(format!("{at}: the id of a person is not random"));
        }
        for (name, part) in &here.parts {
            let [first, second] = &mut numbers;
            let (part, twin) = (first.value(part), second.value(&there.parts[name]));
            if part != twin {
                return Some(format!("{at}: {name}, {}", difference(&part, &twin)));
            }
            let words = part.to_string().to_lowercase();
            let is_silent = matches!(*name, "events" | "audit" | "jobs" | "statements");
            if let Some(word) = WHO.iter().find(|word| is_silent && words.contains(*word)) {
                return Some(format!("{at}: {name} says {word}"));
            }
        }
    }
    (one.len() != other.len()).then(|| "one world has more steps".to_owned())
}

/// Something a careless change could make of an answer, with what the other project knows.
type Leak = fn(&mut Seen, &Abroad);

/// Somebody the other project knows by what was asked for.
fn known<'a>(seen: &Seen, abroad: &'a Abroad) -> Option<&'a Value> {
    let address = seen.asked.get("address")?;
    abroad.people.iter().find(|one| one["address"] == *address)
}

fn answer_of<'a>(seen: &'a mut Seen, operation: &str) -> Option<&'a mut Value> {
    let is_it = seen.operation == operation;
    is_it.then(|| seen.parts.get_mut("answer")).flatten()
}

fn add_all(list: Option<&mut Value>, more: &[Value]) {
    if let Some(list) = list.and_then(Value::as_array_mut) {
        list.extend_from_slice(more);
    }
}

/// One for each row of the table in the spec that an operation of today could break.
const LEAKS: [(&str, Leak); 17] = [
    (
        "adding a person says whether anybody knows them",
        |seen, abroad| {
            if known(seen, abroad).is_some()
                && let Some(answer) = answer_of(seen, "addPerson")
            {
                answer["newHere"] = json!(false);
            }
        },
    ),
    (
        "adding a person asks once more when somebody knows them",
        |seen, abroad| {
            if seen.operation == "addPerson" && known(seen, abroad).is_some() {
                add_all(seen.parts.get_mut("statements"), &[json!("SELECT 1")]);
            }
        },
    ),
    ("a date is the one of the first project", |seen, abroad| {
        let Some(added_at) = known(seen, abroad).map(|one| one["addedAt"].clone()) else {
            return;
        };
        if let Some(answer) = answer_of(seen, "addPerson") {
            answer["person"]["addedAt"] = added_at;
        }
    }),
    ("an id is made from the time", |seen, _| {
        if let Some(answer) = answer_of(seen, "addPerson") {
            answer["person"]["id"] = json!(SystemIds.next().to_string());
        }
    }),
    ("whoever is known elsewhere comes last", |seen, abroad| {
        let is_known = |one: &Value| {
            let mut all = abroad.people.iter();
            all.any(|other| other["address"] == one["address"])
        };
        if let Some(answer) = answer_of(seen, "findPeople")
            && let Some(people) = answer["people"].as_array_mut()
        {
            people.sort_by_key(is_known);
        }
    }),
    (
        "a number counts the people of the workspace",
        |seen, abroad| {
            if let Some(answer) = answer_of(seen, "getPeopleNumbers") {
                let people = answer["people"].as_u64().unwrap_or_default();
                answer["people"] = json!(people + abroad.people.len() as u64);
            }
        },
    ),
    (
        "an error says that another project knows them",
        |seen, abroad| {
            let is_known = !abroad.people.is_empty();
            if let Some(answer) = answer_of(seen, "getPerson")
                && answer["status"] == json!(404)
                && is_known
            {
                answer["message"] = json!("Person is in another project.");
            }
        },
    ),
    (
        "an address is taken when another project has it",
        |seen, abroad| {
            if seen.operation == "updatePerson" && known(seen, abroad).is_some() {
                seen.parts.insert("status", json!(409));
            }
        },
    ),
    (
        "somebody is compared with the people of the other project",
        |seen, abroad| {
            if let Some(answer) = answer_of(seen, "listDuplicates") {
                add_all(answer.get_mut("pairs"), &abroad.people);
            }
        },
    ),
    (
        "two are shown beside each other with what the other project says",
        |seen, abroad| {
            if let Some(answer) = answer_of(seen, "previewMerge") {
                add_all(answer.get_mut("lines"), &abroad.people);
            }
        },
    ),
    (
        "whoever is merged gets the tags of the other project",
        |seen, abroad| {
            if let Some(answer) = answer_of(seen, "mergePeople") {
                add_all(answer.pointer_mut("/person/tags"), &abroad.tags);
            }
        },
    ),
    ("an event says who it is", |seen, _| {
        if seen.operation == "addPerson" {
            let who = seen.asked["address"].clone();
            add_all(seen.parts.get_mut("events"), &[who]);
        }
    }),
    (
        "the audit record has a line of the other project",
        |seen, abroad| {
            if known(seen, abroad).is_some() {
                add_all(seen.parts.get_mut("audit"), &[json!("known already")]);
            }
        },
    ),
    (
        "the tags of the other project are offered",
        |seen, abroad| {
            add_all(answer_of(seen, "listPeopleTags"), &abroad.tags);
        },
    ),
    (
        "the fields of the other project are offered",
        |seen, abroad| {
            add_all(answer_of(seen, "listPeopleFields"), &abroad.fields);
        },
    ),
    (
        "a company is not new when the other project has it",
        |seen, abroad| {
            let name = seen.asked["name"].clone();
            let is_known = abroad.companies.iter().any(|one| one["name"] == name);
            if let Some(answer) = answer_of(seen, "addCompany") {
                answer["newHere"] = json!(!is_known);
            }
        },
    ),
    (
        "a company uses what the other project noted",
        |seen, abroad| {
            let Some(answer) = answer_of(seen, "getCompany") else {
                return;
            };
            let name = answer["company"]["name"].clone();
            let theirs = abroad.companies.iter().find(|one| one["name"] == name);
            if let Some(theirs) = theirs {
                let theirs = theirs["technologies"].as_array().cloned();
                let own = answer.pointer_mut("/company/technologies");
                add_all(own, &theirs.unwrap_or_default());
            }
        },
    ),
];

#[test]
fn every_operation_is_in_the_script() {
    let of_the_script: BTreeSet<String> = script()
        .into_iter()
        .map(|step| step.operation.to_owned())
        .collect();
    let of_the_module: BTreeSet<String> = operations().into_keys().collect();
    assert_eq!(of_the_script, of_the_module);
}

#[tokio::test]
async fn a_project_never_learns_what_another_one_knows() {
    let (with, known) = World::new().await.play(true).await;
    let (without, nobody) = World::new().await.play(false).await;
    assert_eq!(known.people.len(), 5);
    assert_eq!(nobody.people.len(), 0);
    if let Some(told) = told(&with, &without) {
        panic!("{told}");
    }

    // They ask for somebody and something only the other project has, or want to lead there.
    let refused = with
        .iter()
        .filter(|seen| seen.parts["answer"]["code"].is_string());
    let refused: Vec<_> = refused
        .map(|seen| format!("{}: {}", seen.operation, seen.parts["answer"]["message"]))
        .collect();
    assert_eq!(
        refused,
        [
            "getPerson: \"Person was not found.\"",
            "getCompany: \"Company was not found.\"",
            "updateCompany: \"Check the details of this company.\"",
            "savePersonRelations: \"Check the details of this person.\"",
            "previewMerge: \"Person was not found.\"",
        ]
    );

    for (name, leak) in LEAKS {
        let planted = |seen: &[Seen], abroad: &Abroad| {
            let mut seen = seen.to_vec();
            for one in &mut seen {
                leak(one, abroad);
            }
            seen
        };
        let found = told(&planted(&with, &known), &planted(&without, &nobody));
        assert!(found.is_some(), "nobody sees that {name}");
    }
}
