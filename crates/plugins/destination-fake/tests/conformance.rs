// SPDX-License-Identifier: Apache-2.0
//! The fake passes the suite of its contract, and the suite finds a planted mistake in every operation.
#![expect(
    clippy::expect_used,
    reason = "only tests use this file, and a test stops where it fails"
)]

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

use ever_pinler_core::async_trait;
use ever_pinler_core::contract::{Answer, Call, CallError, Contract as _, Failure, Nothing};
use ever_pinler_core::name::OperationName;
use ever_pinler_destination_api::testing::conformance::{self, Bench, Case, Cases, World};
use ever_pinler_destination_api::{
    CheckAsked, DestinationMethod, Handoff, HandoffAsked, Method, Playbook, PreparedChange,
    Question, Receipt, ReceiptAsked, Refused, Reply, SendAsked, Serves, Standing, Stands, Step,
    TargetAsked, TargetFile, TargetRead,
};
use ever_pinler_plugin_api::manifest::Manifest;
use ever_pinler_plugin_api::plugin::Plugin as _;
use ever_pinler_plugin_destination_fake::{DestinationFake, Shelf};
use ever_pinler_source_control_api::SourceControl;
use ever_pinler_submissions_api::ListingTerms;
use serde_json::{Value, json};

/// The shelf as a file says it: its pages, and the number of the next pull request.
struct ShelfWorld(Mutex<BTreeMap<String, Value>>);

impl ShelfWorld {
    fn new() -> Self {
        let pages = include_str!("world.json");
        Self(Mutex::new(serde_json::from_str(pages).expect("the pages")))
    }
}

fn opens(question: &Question) -> Option<&Value> {
    match question {
        Question::Call {
            operation, input, ..
        } if operation.as_str() == "open-pull" => Some(input),
        _ => None,
    }
}

impl World for ShelfWorld {
    fn answer(&self, question: &Question) -> Reply {
        let mut pages = self.0.lock().expect("the pages");
        if let Some(pull) = opens(question) {
            let head = pull["head"].as_str().expect("a head");
            let branch = head.rsplit(':').next().expect("a branch");
            let page = json!({ "status": 200, "body": "41" });
            pages.insert(format!("https://shelf.test/sent/{branch}"), page);
            return Ok(json!({ "number": 41, "url": "https://shelf.test/pull/41" }));
        }
        let Question::Get { url } = question else {
            return Err(CallError::permanent(
                "unknown",
                "the shelf knows no such call",
            ));
        };
        let missing = json!({ "status": 404, "body": "" });
        Ok(pages.get(url).cloned().unwrap_or(missing))
    }

    fn changes(&self, question: &Question) -> bool {
        opens(question).is_some()
    }
}

fn change(method: &str) -> PreparedChange {
    let change = json!({
        "destinationId": "github:shelf/keepers",
        "destinationRevision": 1,
        "method": method,
        "automation": "automatic",
        "repository": "shelf/keepers",
        "base": { "branch": "main", "sha": "shelf-1" },
        "branch": "pinler/add-acme",
        "file": "list",
        "entry": "- Acme",
        "pullRequest": { "title": "Add Acme", "body": "Acme keeps menus." },
        "checklist": [],
    });
    serde_json::from_value(change).expect("a change")
}

fn target(product: &str) -> TargetAsked {
    let playbook = json!({
        "schemaVersion": 1,
        "id": "github:shelf/keepers",
        "revision": 1,
        "kind": "curated-list",
        "name": "The shelf",
        "url": "https://shelf.test",
        "topics": [],
        "accepts": [],
        "method": "github-pull-request",
        "automation": "automatic",
        "policy": { "generatedText": "allowed" },
        "verifiedAt": null,
    });
    let playbook: Playbook = serde_json::from_value(playbook).expect("a playbook");
    let product = json!({
        "name": product,
        "summary": "Keeps menus.",
        "description": "",
    });
    TargetAsked {
        playbook,
        product: serde_json::from_value(product).expect("a product"),
        section: None,
        approved: false,
        heard: Vec::new(),
    }
}

fn on_the_shelf(content: &str, exists: bool) -> TargetRead {
    TargetRead {
        file: Some(TargetFile {
            branch: "main".to_owned(),
            sha: "shelf-1".to_owned(),
            content: content.to_owned(),
        }),
        exists,
        ..TargetRead::default()
    }
}

fn entry(number: u64) -> Receipt {
    Receipt {
        kind: "listing".to_owned(),
        url: format!("https://shelf.test/entries/{number}"),
        number: Some(number),
    }
}

fn send(method: &str, branch: &str) -> SendAsked {
    SendAsked {
        change: change(method),
        branch: branch.to_owned(),
        file: None,
        login: "acme-maker".to_owned(),
        requested_at: "2026-01-02T03:04:05Z".to_owned(),
        heard: Vec::new(),
    }
}

fn check(number: u64) -> CheckAsked {
    CheckAsked {
        change: change("web-form"),
        receipt: entry(number),
        site: Some("https://shelf.test".to_owned()),
        product: Some(ListingTerms {
            name: "Acme".to_owned(),
            terms: vec!["Acme".to_owned()],
            addresses: Vec::new(),
        }),
        heard: Vec::new(),
    }
}

fn receipts(method: &'static str) -> [Case<ReceiptAsked, Result<Receipt, Refused>>; 2] {
    let asked = |url: &str| ReceiptAsked {
        change: change(method),
        url: url.to_owned(),
        site: None,
    };
    let sentence =
        "Give the address of the entry on the shelf, such as https://shelf.test/entries/12.";
    let refused = Refused {
        sentence: sentence.to_owned(),
    };
    [
        Case::new(
            "its own entry",
            asked("https://shelf.test/entries/7"),
            Ok(entry(7)),
        ),
        Case::new(
            "a page elsewhere",
            asked("https://other.test/entries/7"),
            Err(refused),
        ),
    ]
}

fn handoff(method: &'static str) -> Case<HandoffAsked, Handoff> {
    let steps = ["Open the shelf.", "Put the prepared entry on it."];
    let handoff = Handoff {
        steps: steps.map(str::to_owned).to_vec(),
        link: Some("https://shelf.test/new".to_owned()),
    };
    let change = change(method);
    Case::new(method, HandoffAsked { change }, handoff)
}

fn cases() -> Cases {
    let shown = |number: u64| {
        let page = format!("https://shelf.test/entries/{number}");
        Standing::at(Stands::Listed).reason("shown").url(page)
    };
    let missing = Standing::at(Stands::Missing)
        .reason("missing")
        .url("https://shelf.test/entries/9")
        .note("The shelf does not show the entry yet.");
    let unnamed = Standing::at(Stands::Unknown).note("The shelf does not mention Acme.");
    let list = "- Menus by hand\n- Table talk\n";
    let both = [receipts("github-pull-request"), receipts("web-form")];
    Cases {
        targets: vec![
            Case::new("a new product", target("Acme"), on_the_shelf(list, false)),
            Case::new("one it has", target("Table talk"), on_the_shelf(list, true)),
        ],
        receipts: both.into_iter().flatten().collect(),
        handoffs: vec![handoff("github-pull-request"), handoff("web-form")],
        sent: vec![
            Case::new(
                "sent before",
                send("github-pull-request", "pinler/early"),
                Some(entry(12)),
            ),
            Case::new(
                "never sent",
                send("github-pull-request", "pinler/new"),
                None,
            ),
            Case::failing(
                "closed for now",
                send("github-pull-request", "pinler/closed"),
                Failure::Retry,
            ),
        ],
        sends: vec![Case::new(
            "a pull request",
            send("github-pull-request", "pinler/new"),
            entry(41),
        )],
        not_sent: Some(send("web-form", "pinler/new")),
        checks: vec![
            Case::new("shown", check(7), shown(7)),
            Case::new("not there", check(9), missing),
            Case::new("another product", check(8), unnamed),
        ],
    }
}

/// What a planted mistake does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Mistake {
    SendsMoreThanItServes,
    ServesWhatItDoesNotOffer,
    MissesTheProduct,
    TakesEveryAddress,
    HandsOverNothing,
    ForgetsAnEarlierTry,
    AnswersAnotherNumber,
    ShowsWhatIsNotThere,
    ChangesWhileItLooks,
    AsksBeyondItsManifest,
    AsksTheSameTwice,
    NeverEnds,
}

/// The fake with one mistake.
struct Wrong {
    sound: Shelf,
    mistake: Mistake,
}

impl Wrong {
    fn makes(&self, mistake: Mistake) -> bool {
        self.mistake == mistake
    }
}

#[async_trait]
impl DestinationMethod for Wrong {
    async fn describe(&self, call: &Call, nothing: Nothing) -> Answer<Serves> {
        let mut served = self.sound.describe(call, nothing).await?;
        if self.makes(Mistake::SendsMoreThanItServes) {
            served.serves.retain(|one| !served.sends.contains(one));
        }
        if self.makes(Mistake::ServesWhatItDoesNotOffer) {
            served.serves.push(Method::RegistryApi);
        }
        Ok(served)
    }

    async fn read_target(&self, call: &Call, asked: TargetAsked) -> Answer<Step<TargetRead>> {
        let mut read = self.sound.read_target(call, asked).await?;
        if let (true, Step::Done(read)) = (self.makes(Mistake::MissesTheProduct), &mut read) {
            read.exists = false;
        }
        Ok(read)
    }

    async fn receipt(&self, call: &Call, asked: ReceiptAsked) -> Answer<Result<Receipt, Refused>> {
        if self.makes(Mistake::TakesEveryAddress) {
            return Ok(Ok(entry(7)));
        }
        self.sound.receipt(call, asked).await
    }

    async fn handoff(&self, call: &Call, asked: HandoffAsked) -> Answer<Handoff> {
        if self.makes(Mistake::HandsOverNothing) {
            return Ok(Handoff::default());
        }
        self.sound.handoff(call, asked).await
    }

    async fn find_sent(&self, call: &Call, asked: SendAsked) -> Answer<Step<Option<Receipt>>> {
        if self.makes(Mistake::ForgetsAnEarlierTry) {
            return Ok(Step::Done(None));
        }
        if self.makes(Mistake::ChangesWhileItLooks) && asked.heard.is_empty() {
            let sending = self.sound.send(call, asked).await?;
            let Step::Ask(question) = sending else {
                return Ok(Step::Done(None));
            };
            return Ok(Step::Ask(question));
        }
        self.sound.find_sent(call, asked).await
    }

    async fn send(&self, call: &Call, asked: SendAsked) -> Answer<Step<Receipt>> {
        let mut sent = self.sound.send(call, asked).await?;
        if let (true, Step::Done(receipt)) = (self.makes(Mistake::AnswersAnotherNumber), &mut sent)
        {
            *receipt = entry(42);
        }
        Ok(sent)
    }

    async fn check(&self, call: &Call, asked: CheckAsked) -> Answer<Step<Standing>> {
        let so_far = asked.heard.len();
        let page = |url: String| Ok(Step::Ask(Question::Get { url }));
        match self.mistake {
            Mistake::ShowsWhatIsNotThere => {
                let shown = Standing::at(Stands::Listed).reason("shown");
                Ok(Step::Done(shown.url(asked.receipt.url)))
            }
            Mistake::AsksBeyondItsManifest => page("https://elsewhere.test/".to_owned()),
            Mistake::AsksTheSameTwice => page(asked.receipt.url),
            Mistake::NeverEnds => page(format!("https://shelf.test/{so_far}")),
            _ => self.sound.check(call, asked).await,
        }
    }
}

struct ShelfBench(Arc<dyn DestinationMethod>);

fn shelf() -> Shelf {
    Shelf::built_in().expect("the file of the crate")
}

impl Bench for ShelfBench {
    fn manifest(&self) -> Manifest {
        DestinationFake(shelf()).manifest()
    }

    fn method(&self) -> Arc<dyn DestinationMethod> {
        Arc::clone(&self.0)
    }

    fn world(&self) -> Arc<dyn World> {
        Arc::new(ShelfWorld::new())
    }

    fn cases(&self) -> Cases {
        cases()
    }
}

async fn run_with(mistake: Mistake) {
    let sound = shelf();
    let wrong = Wrong { sound, mistake };
    conformance::method(&ShelfBench(Arc::new(wrong))).await;
}

#[tokio::test]
async fn the_fake_keeps_the_rules_of_a_method() {
    conformance::method(&ShelfBench(Arc::new(shelf()))).await;
}

#[test]
fn its_one_way_to_change_something_is_in_its_manifest() {
    let question = Question::Call {
        contract: <dyn SourceControl>::CONTRACT,
        operation: OperationName::from_static("open-pull"),
        input: json!({}),
    };
    assert!(ShelfWorld::new().changes(&question));
    let manifest = DestinationFake(shelf()).manifest();
    assert_eq!(manifest.uses, [<dyn SourceControl>::CONTRACT]);
}

#[tokio::test]
#[should_panic(expected = "and does not serve it")]
async fn a_method_that_sends_more_than_it_serves_is_found() {
    run_with(Mistake::SendsMoreThanItServes).await;
}

#[tokio::test]
#[should_panic(expected = "its manifest does not offer what it serves")]
async fn a_way_in_its_manifest_does_not_offer_is_found() {
    run_with(Mistake::ServesWhatItDoesNotOffer).await;
}

#[tokio::test]
#[should_panic(expected = "read-target, one it has")]
async fn a_product_it_misses_is_found() {
    run_with(Mistake::MissesTheProduct).await;
}

#[tokio::test]
#[should_panic(expected = "receipt, a page elsewhere")]
async fn an_address_of_somebody_else_is_found() {
    run_with(Mistake::TakesEveryAddress).await;
}

#[tokio::test]
#[should_panic(expected = "nothing a person can do")]
async fn an_empty_handoff_is_found() {
    run_with(Mistake::HandsOverNothing).await;
}

#[tokio::test]
#[should_panic(expected = "find-sent, sent before")]
async fn a_forgotten_try_is_found() {
    run_with(Mistake::ForgetsAnEarlierTry).await;
}

#[tokio::test]
#[should_panic(expected = "send, a pull request")]
async fn a_wrong_number_is_found() {
    run_with(Mistake::AnswersAnotherNumber).await;
}

#[tokio::test]
#[should_panic(expected = "check, not there")]
async fn an_entry_that_is_not_there_is_found() {
    run_with(Mistake::ShowsWhatIsNotThere).await;
}

#[tokio::test]
#[should_panic(expected = "it changes something outside of a send")]
async fn a_change_while_it_only_looks_is_found() {
    run_with(Mistake::ChangesWhileItLooks).await;
}

#[tokio::test]
#[should_panic(expected = "asks for something its manifest does not name")]
async fn a_question_beyond_its_manifest_is_found() {
    run_with(Mistake::AsksBeyondItsManifest).await;
}

#[tokio::test]
#[should_panic(expected = "asked_twice")]
async fn a_method_that_repeats_itself_is_found() {
    run_with(Mistake::AsksTheSameTwice).await;
}

#[tokio::test]
#[should_panic(expected = "too_many_questions")]
async fn a_method_that_never_ends_is_found() {
    run_with(Mistake::NeverEnds).await;
}
