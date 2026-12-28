// SPDX-License-Identifier: Apache-2.0
//! Who may call what, and that nobody learns anything about another project or workspace.

use super::*;

/// Every operation that changes something, for a person, a source, a tag and a note that may not be there.
fn changes(id: &str) -> Vec<(Method, String, Value)> {
    let at = |rest: String| of(BOATS, &rest);
    vec![
        (
            Method::POST,
            at(String::new()),
            a_customer("mia@example.com"),
        ),
        (Method::PATCH, at(format!("/{id}")), json!({ "phone": "1" })),
        (
            Method::POST,
            at(format!("/{id}/sources")),
            json!({ "source": { "basis": "customer" } }),
        ),
        (
            Method::POST,
            at(format!("/sources/{id}/strike")),
            json!({ "why": "Wrong" }),
        ),
        (
            Method::PUT,
            at(format!("/{id}/tags")),
            json!({ "tags": ["Press"] }),
        ),
        (
            Method::PATCH,
            at(format!("/tags/{id}")),
            json!({ "name": "News" }),
        ),
        (Method::DELETE, at(format!("/tags/{id}")), Value::Null),
        (
            Method::POST,
            at(format!("/{id}/notes")),
            json!({ "text": "Hello" }),
        ),
        (
            Method::PATCH,
            at(format!("/notes/{id}")),
            json!({ "text": "Hello" }),
        ),
        (Method::DELETE, at(format!("/notes/{id}")), Value::Null),
        (
            Method::PUT,
            at(format!("/{id}/facts")),
            json!({ "facts": [{ "name": "people.role", "value": "Press" }] }),
        ),
        (
            Method::PUT,
            at(format!("/{id}/positions")),
            json!({ "present": { "role": "Press" }, "earlier": [] }),
        ),
        (
            Method::PUT,
            at(format!("/{id}/relations")),
            json!({ "looksAfter": ["Press page"], "introducedBy": [{ "name": "Mia Press" }] }),
        ),
        (
            Method::POST,
            at("/fields".to_owned()),
            json!({ "label": "Press card", "kind": "text" }),
        ),
        (
            Method::PATCH,
            at("/fields/press_card".to_owned()),
            json!({ "label": "Card" }),
        ),
        (
            Method::DELETE,
            at("/fields/press_card".to_owned()),
            Value::Null,
        ),
        (
            Method::POST,
            at(format!("/duplicates/{id}/different")),
            Value::Null,
        ),
        (
            Method::POST,
            at("/merge".to_owned()),
            json!({ "stays": id, "goes": id }),
        ),
        (Method::POST, at(format!("/merges/{id}/undo")), Value::Null),
    ]
}

/// The same for a company that may not be there.
fn changes_of_companies(id: &str) -> Vec<(Method, String, Value)> {
    let at = |rest: String| of_companies(BOATS, &rest);
    vec![
        (
            Method::POST,
            at(String::new()),
            json!({ "name": "Cedar Tools" }),
        ),
        (
            Method::PATCH,
            at(format!("/{id}")),
            json!({ "country": "DE" }),
        ),
        (
            Method::PUT,
            at(format!("/{id}/facts")),
            json!({ "technologies": { "add": ["PostgreSQL"] } }),
        ),
        (
            Method::PUT,
            at(format!("/{id}/tags")),
            json!({ "tags": ["Press"] }),
        ),
        (
            Method::POST,
            at(format!("/{id}/notes")),
            json!({ "text": "Hello" }),
        ),
    ]
}

fn questions_about_companies(id: &str) -> Vec<(Method, String, Value)> {
    let at = |rest: &str| of_companies(BOATS, rest);
    vec![
        (Method::POST, at("/search"), json!({ "search": "birch" })),
        (Method::GET, at(&format!("/{id}")), Value::Null),
        (Method::GET, at(&format!("/{id}/notes")), Value::Null),
    ]
}

/// Somebody and a company, and everything that can be asked and changed about them.
struct Everything {
    questions: Vec<(Method, String, Value)>,
    changes: Vec<(Method, String, Value)>,
}

impl Everything {
    async fn of(server: &Server) -> Self {
        let ines = server.add(BOATS, a_customer("ines@example.com")).await;
        let birch = json!({ "site": "birch.example.com" });
        let birch = server.add_company(BOATS, birch).await;
        let tom = server.add(BOATS, a_customer("tom@example.com")).await;
        let (person, company) = (id_of(&ines), company_of(&birch));
        let mut questions = questions(person);
        questions.push(preview_of(person, id_of(&tom)));
        Self {
            questions: [questions, questions_about_companies(company)].concat(),
            changes: [changes(person), changes_of_companies(company)].concat(),
        }
    }
}

fn questions(id: &str) -> Vec<(Method, String, Value)> {
    vec![
        (
            Method::POST,
            of(BOATS, "/search"),
            json!({ "search": "ines" }),
        ),
        (Method::GET, of(BOATS, "/numbers"), Value::Null),
        (Method::GET, of(BOATS, &format!("/{id}")), Value::Null),
        (Method::GET, of(BOATS, "/tags"), Value::Null),
        (Method::GET, of(BOATS, &format!("/{id}/notes")), Value::Null),
        (Method::GET, of(BOATS, &format!("/{id}/facts")), Value::Null),
        (Method::GET, of(BOATS, "/fields"), Value::Null),
        (Method::GET, of(BOATS, "/duplicates"), Value::Null),
        (Method::GET, of(BOATS, "/merges"), Value::Null),
    ]
}

/// The only question about two people.
fn preview_of(stays: &str, goes: &str) -> (Method, String, Value) {
    let two = json!({ "stays": stays, "goes": goes });
    (Method::POST, of(BOATS, "/merge/preview"), two)
}

impl Server {
    async fn try_all(
        &self,
        caller: &Principal,
        operations: Vec<(Method, String, Value)>,
    ) -> Vec<(StatusCode, Value)> {
        let mut answers = Vec::new();
        for (method, path, body) in operations {
            let body = (!body.is_null()).then_some(body);
            answers.push(self.ask(caller, method, &path, body).await);
        }
        answers
    }
}

fn all_refused(answers: &[(StatusCode, Value)], code: &str) {
    for (status, answer) in answers {
        assert_eq!(*status, StatusCode::FORBIDDEN, "{answer}");
        assert_eq!(answer["code"], json!(code));
    }
}

fn all_answered(answers: &[(StatusCode, Value)]) {
    for (status, answer) in answers {
        assert_eq!(*status, StatusCode::OK, "{answer}");
    }
}

#[tokio::test]
async fn a_viewer_reads_and_changes_nothing() {
    let server = server().await;
    let every = Everything::of(&server).await;
    let viewer = somebody(2, Role::Viewer);
    all_answered(&server.try_all(&viewer, every.questions).await);
    let refused = server.try_all(&viewer, every.changes).await;
    all_refused(&refused, "viewer_read_only");
}

#[tokio::test]
async fn a_visitor_reads_and_signs_up_to_add_people() {
    let server = server().await;
    let every = Everything::of(&server).await;
    let Caller::Account(person) = somebody(2, Role::Owner).caller else {
        panic!("an account");
    };
    let visitor = Principal {
        caller: Caller::Visitor {
            person,
            expires_at: None,
        },
        ..editor()
    };
    all_answered(&server.try_all(&visitor, every.questions).await);
    let refused = server.try_all(&visitor, every.changes).await;
    all_refused(&refused, "ACCOUNT_REQUIRED");
    assert_eq!(refused[0].1["message"], json!("Sign up to add people."));
}

/// The public demo is a flag of the installation, which the guard of the test host does not raise.
#[test]
fn the_demo_keeps_no_people() {
    let (_, document, _) = PeopleModule.router().into_parts();
    let document = serde_json::to_value(&document).expect("a document");
    let paths = document["paths"].as_object().expect("paths");
    let operations = paths.values().filter_map(Value::as_object).flatten();
    let sentence = json!("The demo keeps no people. Open your own workspace to add some.");
    let mut count = 0;
    for (_, operation) in operations {
        let policy = &operation[ever_pinler_http::POLICY_EXTENSION];
        assert_eq!(
            policy["access"]["demo_unavailable"], sentence,
            "{operation}"
        );
        count += 1;
    }
    let id = Uuid::from_u128(1).to_string();
    let of_people = questions(&id).len() + changes(&id).len();
    let of_the_rest = questions_about_companies(&id).len() + changes_of_companies(&id).len();
    assert_eq!(
        count,
        of_people + of_the_rest + 1,
        "and the preview of a merge"
    );
}

/// A key of today reads runs and prices. It was made before there were people, so it sees none.
#[tokio::test]
async fn a_key_needs_a_scope_for_people() {
    let server = server().await;
    let Everything { questions, changes } = Everything::of(&server).await;
    let of_today = key_with(&["read", "research"]);
    let both = [questions.clone(), changes.clone()].concat();
    let refused = server.try_all(&of_today, both).await;
    all_refused(&refused, "key_not_allowed");
    let reads = key_with(&["people.read"]);
    all_answered(&server.try_all(&reads, questions.clone()).await);
    let refused = server.try_all(&reads, changes).await;
    all_refused(&refused, "key_not_allowed");
    let writes = key_with(&["people.write"]);
    all_answered(&server.try_all(&writes, questions).await);
    let ines = server.add(BOATS, a_customer("ines@example.com")).await;
    let path = of(BOATS, &format!("/{}/notes", id_of(&ines)));
    let text = Some(json!({ "text": "From the shop" }));
    let (status, note) = server.ask(&writes, Method::POST, &path, text).await;
    assert_eq!(status, StatusCode::CREATED, "{note}");
    assert_eq!(note["writtenBy"], json!({ "kind": "key", "name": null }));
    assert_eq!(note["mayChange"], json!(true));
}

/// Somebody another project knows is as unknown here as somebody nobody ever heard of.
#[tokio::test]
async fn an_id_of_another_project_answers_like_one_that_never_was() {
    let server = server().await;
    let ines = server.add(TOOLS, a_customer("ines@example.com")).await;
    let nobody = Uuid::from_u128(1).to_string();
    let source = ines["sources"][0]["id"].as_str().expect("an id");
    let of_person = |id: &str| [questions(id)[2..3].to_vec(), changes(id)[1..3].to_vec()].concat();
    let theirs = server.try_all(&editor(), of_person(id_of(&ines))).await;
    let nobodys = server.try_all(&editor(), of_person(&nobody)).await;
    assert_eq!(theirs, nobodys);
    for (status, answer) in &theirs {
        assert_eq!(*status, StatusCode::NOT_FOUND);
        assert_eq!(answer["message"], json!("Person was not found."));
    }
    let strike = |id: &str| vec![changes(id)[3].clone()];
    let theirs = server.try_all(&editor(), strike(source)).await;
    let nobodys = server.try_all(&editor(), strike(&nobody)).await;
    assert_eq!(theirs, nobodys);
    assert_eq!(theirs[0].0, StatusCode::NOT_FOUND);

    // She is new here all the same, and nothing says that she is known elsewhere.
    let here = server.add(BOATS, a_customer("ines@example.com")).await;
    let known = server.add(BOATS, a_customer("mia@example.com")).await;
    assert_eq!(here["newHere"], json!(true));
    let shape = |added: &Value| {
        let mut added = added.clone();
        added["person"]["id"] = Value::Null;
        added["person"]["address"] = Value::Null;
        added["sources"][0]["id"] = Value::Null;
        added
    };
    assert_eq!(shape(&here), shape(&known));
}

#[tokio::test]
async fn the_project_of_another_workspace_is_not_there() {
    let server = server().await;
    let body = Some(a_customer("ines@example.com"));
    let path = of(ELSEWHERE, "");
    let (status, _) = server.ask(&editor(), Method::POST, &path, body).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let numbers = of(ELSEWHERE, "/numbers");
    let (status, _) = server.ask(&editor(), Method::GET, &numbers, None).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

/// Whoever listens or reads the record learns an id and never who it is.
#[tokio::test]
async fn no_event_says_who_somebody_is() {
    let server = server().await;
    let mut person = a_customer("ines@example.com");
    person["firstName"] = json!("Ines");
    let ines = server.add(BOATS, person).await;
    let id = id_of(&ines);
    let every = server.try_all(&editor(), changes(id)).await;
    assert_eq!(every[0].0, StatusCode::OK);
    let events = server.host.events();
    assert_ne!(events.len(), 0);
    for event in events {
        let told = serde_json::to_string(&event).expect("JSON");
        let told = told.to_lowercase();
        for word in ["ines", "mia@", "example.com", "press", "hello"] {
            assert!(!told.contains(word), "{word} in {told}");
        }
    }
}
