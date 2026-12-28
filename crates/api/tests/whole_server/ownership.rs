// SPDX-License-Identifier: Apache-2.0
//! The proof that a site belongs to a workspace, with the two plugins that look for it, against the conversation the old
//! server had with its owner.

use std::sync::{Arc, Mutex, PoisonError};

use axum::http::{Method, StatusCode};
use ever_pinler_api::compose;
use ever_pinler_core::async_trait;
use ever_pinler_core::principal::Principal;
use ever_pinler_plugin_api::outbound::{
    BodyReader, HttpRequest, HttpStream, Outbound, OutboundError, Reason,
};
use ever_pinler_test_utils::{operator_of, two_workspaces};
use serde_json::{Value, json};
use time::Duration;

use crate::server::Server;

const RECORDED: &str = include_str!("../../../../tests/golden/projects/ownership.json");
const SITE: &str = "slotwise.invalid";

/// What the domain of the site says: its text records, and its home page when it has one.
struct Domain {
    records: Result<Vec<String>, Reason>,
    page: Option<String>,
}

/// The internet with this one domain in it.
struct Site(Mutex<Domain>);

impl Site {
    fn new() -> Arc<Self> {
        let nothing = Domain {
            records: Err(Reason::NameNotFound),
            page: None,
        };
        Arc::new(Self(Mutex::new(nothing)))
    }

    fn says(&self, records: Result<Vec<String>, Reason>) {
        self.change(|domain| domain.records = records);
    }

    fn change(&self, change: impl FnOnce(&mut Domain)) {
        change(&mut self.0.lock().unwrap_or_else(PoisonError::into_inner));
    }
}

/// A page that comes in one piece.
struct Page(Option<Vec<u8>>);

#[async_trait]
impl BodyReader for Page {
    async fn next(&mut self) -> Result<Option<Vec<u8>>, OutboundError> {
        Ok(self.0.take())
    }
}

#[async_trait]
impl Outbound for Site {
    async fn open(&self, request: HttpRequest) -> Result<HttpStream, OutboundError> {
        let domain = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        let page = domain.page.as_ref().filter(|_| {
            let host = request.url.host_str();
            host == Some(SITE)
        });
        let Some(page) = page else {
            return Err(OutboundError::new(Reason::NameNotFound, "no such name"));
        };
        Ok(HttpStream {
            status: 200,
            url: request.url,
            headers: vec![("content-type".to_owned(), "text/html".to_owned())],
            body: Box::new(Page(Some(page.clone().into_bytes()))),
        })
    }

    async fn text_records(&self, host: &str) -> Result<Vec<String>, OutboundError> {
        assert_eq!(host, SITE, "only the domain of the project is asked");
        let domain = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        let records = domain.records.clone();
        records.map_err(|reason| OutboundError::new(reason, "made up"))
    }
}

/// What the domain says after a change the recording describes.
fn after(change: &str, token: &str) -> Result<Vec<String>, Reason> {
    let own = format!("pinler-site-verification={token}");
    if change.ends_with("hold another value") {
        return Ok(vec!["pinler-site-verification=somebody-else".to_owned()]);
    }
    // A record in two parts comes as one text, joined by whoever asks the name server.
    if change.ends_with("<token:1>") || change.ends_with("comes in two parts") {
        return Ok(vec!["v=spf1 -all".to_owned(), own]);
    }
    if change.ends_with("is taken away") {
        return Err(Reason::NameNotFound);
    }
    assert!(change.ends_with("fails"), "an unknown change: {change}");
    Err(Reason::NameNotResolved)
}

/// The recording names an id, a token and the moments of its checks where every server has its own.
#[derive(Default)]
struct Names {
    id: String,
    token: String,
    /// The moment of a recorded check, and when it ran here.
    moments: Vec<(String, String)>,
}

impl Names {
    fn learn(&mut self, answer: &Value) {
        if let Some(id) = answer["id"].as_str() {
            id.clone_into(&mut self.id);
        }
        if let Some(token) = answer["token"].as_str() {
            token.clone_into(&mut self.token);
        }
    }

    fn put_into(&self, recorded: &str) -> String {
        let recorded = recorded.replace("<id:1>", &self.id);
        let recorded = recorded.replace("<token:1>", &self.token);
        let moments = self.moments.iter();
        moments.fold(recorded, |text, (before, here)| text.replace(before, here))
    }

    fn put_into_answer(&self, recorded: &Value) -> Value {
        let recorded = self.put_into(&recorded.to_string());
        serde_json::from_str(&recorded).expect("an answer")
    }
}

/// A recorded answer about the proof as it reads here, where `before` is the answer to the request before it. Two things
/// are new: an answer says when the proof was last seen, and name servers that do not answer take no proof away.
fn as_here(mut recorded: Value, before: &Value) -> Value {
    recorded["lastSeenAt"] = match &recorded["verified"] {
        Value::Bool(true) => recorded["checkedAt"].clone(),
        _ => Value::Null,
    };
    let problem = recorded["problems"][0].as_str().unwrap_or_default();
    if problem.starts_with("DNS did not answer") {
        for member in ["verified", "method", "verifiedAt", "lastSeenAt"] {
            recorded[member] = before[member].clone();
        }
        // The home page has nothing to do with a proof by the record.
        let problems = recorded["problems"].as_array_mut().expect("problems");
        problems.truncate(1);
    }
    recorded
}

#[tokio::test]
async fn the_owner_of_a_site_gets_the_recorded_answers() {
    let site = Site::new();
    let server = Server::reaching(site.clone(), &compose(), &[]).await;
    let [owner, other] = two_workspaces().map(|workspace| operator_of(&workspace));
    let mut names = Names::default();
    let mut last = Value::Null;
    let recorded: Value = serde_json::from_str(RECORDED).expect("the recording");
    let mut compared = 0;
    for step in recorded["steps"].as_array().expect("the steps") {
        // The old server let a person check every second. This one waits a minute between two looks at a site.
        server.pass(Duration::MINUTE);
        let recorded_at = step["at"].as_str().expect("a time").to_owned();
        let here = ever_pinler_core::moment::text(server.now()).expect("a time");
        names.moments.push((recorded_at, here));
        if let Some(change) = step["change"].as_str() {
            site.says(after(change, &names.token));
            continue;
        }
        let request = &step["request"];
        let caller = match request["headers"]["authorization"].as_str() {
            Some("PinlerSession <session:owner>") => &owner,
            Some("PinlerSession <session:other>") => &other,
            // What a viewer may do is asked at the guard, before an operation.
            _ => continue,
        };
        let path = names.put_into(request["path"].as_str().expect("a path"));
        if !path.starts_with("/v1/projects") {
            continue;
        }
        let method = if request["method"] == "GET" {
            Method::GET
        } else {
            Method::POST
        };
        let body = request["body"]["json"].as_object();
        let body = body.map(|body| Value::Object(body.clone()));
        let (status, answer) = server.ask(caller, (method, &path), body).await;
        names.learn(&answer);
        let case = &step["case"];
        assert_eq!(status.as_u16(), step["answer"]["status"], "{case}");
        let mut expected = names.put_into_answer(&step["answer"]["body"]["json"]);
        if status.is_client_error() {
            // The sentence is the promise; the rest of a refusal has a form of its own here.
            expected = expected["message"].take();
            assert_eq!(answer["message"], expected, "{case}");
        } else {
            if path.contains("/ownership") {
                expected = as_here(expected, &last);
            }
            assert_eq!(answer, expected, "{case}");
            last = answer;
        }
        compared += 1;
    }
    assert_eq!(compared, 14);
    assert_eq!(names.token.len(), 24);
}

/// Makes a project for the site and asks for its token.
async fn begun(server: &Server, owner: &Principal) -> (String, String) {
    let project = json!({ "name": "Slotwise", "domain": SITE });
    let made = server.ask(owner, (Method::POST, "/v1/projects"), Some(project));
    let (status, made) = made.await;
    assert_eq!(status, StatusCode::CREATED, "{made}");
    let id = made["id"].as_str().expect("an id");
    let path = format!("/v1/projects/{id}/ownership");
    let (_, begun) = server.ask(owner, (Method::GET, &path), None).await;
    let tag = begun["metaTag"].as_str().expect("a tag");
    (format!("{path}/check"), tag.to_owned())
}

#[tokio::test]
async fn the_tag_of_one_workspace_proves_nothing_for_another() {
    let site = Site::new();
    let server = Server::reaching(site.clone(), &compose(), &[]).await;
    let [owner, other] = two_workspaces().map(|workspace| operator_of(&workspace));
    let (own_check, tag) = begun(&server, &owner).await;
    let (other_check, other_tag) = begun(&server, &other).await;
    assert_ne!(tag, other_tag);
    let page = format!("<html><head>{tag}</head></html>");
    site.change(|domain| domain.page = Some(page));

    let (_, proven) = server.ask(&owner, (Method::POST, &own_check), None).await;
    assert_eq!(proven["verified"], true, "{proven}");
    assert_eq!(proven["method"], "meta");
    let refused = server.ask(&other, (Method::POST, &other_check), None);
    let (_, refused) = refused.await;
    assert_eq!(refused["verified"], false, "{refused}");
    assert_eq!(
        refused["problems"][1],
        "https://slotwise.invalid/ has no pinler-site-verification meta tag with this project's token."
    );
}
