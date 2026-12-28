// SPDX-License-Identifier: Apache-2.0
//! The plugin passes the suite of its contract over a made-up host: a list it reads, a fork it writes to, and pull
//! requests and issues it opens once.
#![expect(
    clippy::expect_used,
    clippy::panic,
    reason = "a test stops where it fails"
)]

use std::sync::{Arc, Mutex};

use ever_pinler_core::contract::Failure;
use ever_pinler_destination_api::testing::conformance::{self, Bench, Case, Cases, World};
use ever_pinler_destination_api::testing::made_up::{self, change, playbook, read, target};
use ever_pinler_destination_api::{
    CheckAsked, DestinationMethod, FileOver, Handoff, HandoffAsked, PreparedChange, Question,
    Receipt, ReceiptAsked, Refused, Reply, SendAsked, Standing, Stands, TargetAsked, TargetFile,
    TargetRead,
};
use ever_pinler_destinations::methods::GithubMethod;
use ever_pinler_plugin_api::manifest::Manifest;
use ever_pinler_plugin_api::plugin::Plugin as _;
use ever_pinler_plugin_destination_github::GitHubLists;
use ever_pinler_source_control_api::{Effect, effect_of};
use serde_json::{Value, json};

const LIST: &str = "example-org/awesome-databases";
const BRANCH: &str = "pinler/add-pg-bridge";
const TEXT: &str = "# Databases\n\n- [Early](https://early.example.com) - Early.\n";

/// What the host holds: the file on the branch of the fork, and what was opened.
#[derive(Default)]
struct Kept {
    written: Option<String>,
    opened: Vec<String>,
}

/// The host.
#[derive(Default)]
struct Host(Mutex<Kept>);

fn thread(open: bool, merged: bool, comments: &Value) -> Value {
    json!({
        "url": format!("https://github.com/{LIST}/pull/12"),
        "open": open,
        "merged": merged,
        "stateReason": null,
        "author": "bench-maker",
        "reviews": [],
        "comments": comments,
    })
}

impl Kept {
    fn answer(&mut self, operation: &str, input: &Value) -> Value {
        let number = |kind: &str| json!({ "url": format!("https://github.com/{LIST}/{kind}/12"), "number": 12 });
        let found = |kept: &Self, name: &Value| kept.opened.iter().any(|one| *name == **one);
        match operation {
            "file" => json!({ "branch": "main", "sha": "list-1", "content": TEXT }),
            "mentions" => json!([]),
            "fork" => json!({ "repository": "bench-maker/awesome-databases" }),
            "branch-head" => json!({ "branch": "main", "sha": "list-1" }),
            "ensure-branch" => json!({}),
            "read-file" => {
                let content = self.written.as_deref().unwrap_or(TEXT);
                json!({ "sha": "file-1", "content": content })
            }
            "write-file" => {
                assert_eq!(input["repository"], "bench-maker/awesome-databases");
                assert_eq!(input["branch"], BRANCH);
                self.written = input["content"].as_str().map(str::to_owned);
                json!({})
            }
            "open-pull" => {
                assert!(self.written.is_some(), "the file is on the branch first");
                self.opened
                    .extend(input["head"].as_str().map(str::to_owned));
                number("pull")
            }
            "open-issue" => {
                self.opened
                    .extend(input["title"].as_str().map(str::to_owned));
                number("issues")
            }
            "find-pull" if found(self, &input["head"]) => number("pull"),
            "find-issue" if found(self, &input["title"]) => number("issues"),
            "find-pull" | "find-issue" => Value::Null,
            "thread" => match input["number"].as_u64() {
                Some(12) => thread(true, false, &json!([])),
                Some(13) => thread(false, true, &json!([])),
                Some(14) => thread(false, false, &json!([])),
                Some(15) => {
                    let url = format!("https://github.com/{LIST}/pull/12#comment-1");
                    let comment = json!({ "login": "keeper", "bot": false, "createdAt": "2026-01-03T00:00:00Z", "url": url });
                    thread(true, false, &json!([comment]))
                }
                _ => Value::Null,
            },
            other => panic!("the plugin asked for {other}"),
        }
    }
}

impl World for Host {
    fn answer(&self, question: &Question) -> Reply {
        let Question::Call {
            operation, input, ..
        } = question
        else {
            panic!("it reads through its contract only: {question:?}");
        };
        let mut kept = self.0.lock().expect("what the host holds");
        Ok(kept.answer(operation.as_str(), input))
    }

    fn changes(&self, question: &Question) -> bool {
        matches!(question, Question::Call { operation, .. } if effect_of(operation.as_str()) == Effect::Changes)
    }
}

fn pull() -> PreparedChange {
    change(
        "github-pull-request",
        &json!({
            "repository": LIST,
            "base": { "branch": "main", "sha": "list-1" },
            "branch": BRANCH,
            "file": "README.md",
            "entry": "- [Pg Bridge](https://pg-bridge.example.com) - Bridge.",
            "line": 4,
            "pullRequest": { "title": "Add Pg Bridge", "body": "A bridge." },
        }),
    )
}

fn issue() -> PreparedChange {
    let issue =
        json!({ "repository": LIST, "title": "Add Pg Bridge", "body": "A bridge.", "form": null });
    change("github-issue", &json!({ "issue": issue }))
}

fn send(change: PreparedChange, original: &str) -> SendAsked {
    SendAsked {
        file: Some(FileOver {
            path: "README.md".to_owned(),
            content: format!("{TEXT}- [Pg Bridge](https://pg-bridge.example.com) - Bridge.\n"),
            original: Some(original.to_owned()),
        }),
        ..made_up::send(change, BRANCH)
    }
}

fn check(kind: &str, number: Option<u64>) -> CheckAsked {
    read(json!({
        "change": pull(),
        "receipt": { "kind": kind, "url": format!("https://github.com/{LIST}/pull/12"), "number": number },
        "site": null,
        "product": null,
        "heard": [],
    }))
}

fn address(kind: &str) -> String {
    format!("https://github.com/{LIST}/{kind}/12")
}

fn opened(kind: &str, path: &str) -> Value {
    json!({ "kind": kind, "url": address(path), "number": 12 })
}

fn targets() -> Vec<Case<TargetAsked, TargetRead>> {
    let of_a_list = json!({
        "kind": "curated-list",
        "method": "github-pull-request",
        "target": {
            "layout": "markdown-list",
            "repository": LIST,
            "file": "README.md",
            "sections": "single",
            "section": "Databases",
            "ordering": "append",
        },
    });
    let list = TargetRead {
        file: Some(TargetFile {
            branch: "main".to_owned(),
            sha: "list-1".to_owned(),
            content: TEXT.to_owned(),
        }),
        earlier: Some(Vec::new()),
        ..TargetRead::default()
    };
    let asked = target(&playbook(&of_a_list), "pg-bridge");
    vec![Case::new("a list", asked, list)]
}

fn receipts() -> Vec<Case<ReceiptAsked, Result<Receipt, Refused>>> {
    let no_pull = format!(
        "Give the address of the pull request on {LIST}, such as https://github.com/{LIST}/pull/123."
    );
    let no_issue = format!(
        "Give the address of the issue on {LIST}, such as https://github.com/{LIST}/issues/123."
    );
    let elsewhere = "https://github.com/other/list/pull/1";
    let case = |name, change, url: &str, came| made_up::receipt(name, change, url, None, came);
    vec![
        case(
            "a pull request",
            pull(),
            &address("pull"),
            Ok(opened("pull-request", "pull")),
        ),
        case("another list", pull(), elsewhere, Err(no_pull.as_str())),
        case(
            "an issue",
            issue(),
            &address("issues"),
            Ok(opened("issue", "issues")),
        ),
        case(
            "no issue",
            issue(),
            &address("pull"),
            Err(no_issue.as_str()),
        ),
    ]
}

fn handoffs() -> Vec<Case<HandoffAsked, Handoff>> {
    let pull_steps = json!({
        "steps": [
            format!("Fork {LIST} with your own GitHub login if you cannot push to it."),
            format!("Create the branch {BRANCH} from main."),
            "In README.md, insert the prepared entry as line 4, between the lines shown as before and after. Change nothing else.",
            "Commit, push and open a pull request against main with the prepared title and body.",
            format!("If a pull request from {BRANCH} is already open, record that one instead of opening another."),
            "Call record_submission_result with the address you got.",
        ],
        "link": format!("https://github.com/{LIST}/edit/main/README.md"),
    });
    let issue_steps = json!({
        "steps": [
            format!("Open an issue on {LIST} with the prepared title and body."),
            "Call record_submission_result with the address you got.",
        ],
        "link": format!("https://github.com/{LIST}/issues/new?title=Add+Pg+Bridge&body=A+bridge."),
    });
    let case = |name, change, steps| Case::new(name, HandoffAsked { change }, read(steps));
    vec![
        case("a pull request", pull(), pull_steps),
        case("an issue", issue(), issue_steps),
    ]
}

fn sends() -> Vec<Case<SendAsked, Receipt>> {
    let mut nothing = send(pull(), TEXT);
    nothing.change.pull_request = None;
    let done = |name, change, receipt| Case::new(name, send(change, TEXT), read(receipt));
    let moved = send(pull(), "another list");
    vec![
        done("a pull request", pull(), opened("pull-request", "pull")),
        done("an issue", issue(), opened("issue", "issues")),
        Case::failing("the list moved", moved, Failure::Retry),
        Case::failing("no pull request to open", nothing, Failure::Permanent),
    ]
}

fn checks() -> Vec<Case<CheckAsked, Standing>> {
    let at =
        |stands: Stands, reason: &str| Standing::at(stands).reason(reason).url(address("pull"));
    let comment = format!("https://github.com/{LIST}/pull/12#comment-1");
    let asked = Standing::at(Stands::NeedsYou)
        .reason("comment")
        .url(comment);
    let unknown = format!("GitHub has no pull request at https://github.com/{LIST}/pull/12.");
    let unfollowed = "Pinler follows pull requests, issues and listing pages. Record the listing page once the destination shows it.";
    let case = |name, number, came| Case::new(name, check("pull-request", number), came);
    vec![
        case(
            "open",
            Some(12),
            Standing::at(Stands::Waiting).url(address("pull")),
        ),
        case("merged", Some(13), at(Stands::Accepted, "merged")),
        case("closed", Some(14), at(Stands::Declined, "closed")),
        case("a question", Some(15), asked),
        case(
            "not there",
            Some(16),
            Standing::at(Stands::Unknown).note(unknown),
        ),
        case(
            "no number",
            None,
            Standing::at(Stands::NotFollowed).note(unfollowed),
        ),
    ]
}

fn cases() -> Cases {
    Cases {
        targets: targets(),
        receipts: receipts(),
        handoffs: handoffs(),
        sent: vec![
            Case::new("no pull request before", send(pull(), TEXT), None),
            Case::new("no issue before", send(issue(), TEXT), None),
        ],
        sends: sends(),
        not_sent: None,
        checks: checks(),
    }
}

/// The plugin with the other side of the suite.
struct Tested;

impl Bench for Tested {
    fn manifest(&self) -> Manifest {
        GitHubLists.manifest()
    }

    fn method(&self) -> Arc<dyn DestinationMethod> {
        Arc::new(GithubMethod)
    }

    fn world(&self) -> Arc<dyn World> {
        Arc::new(Host::default())
    }

    fn cases(&self) -> Cases {
        cases()
    }
}

#[tokio::test]
async fn it_keeps_the_rules_of_a_way_into_a_destination() {
    conformance::method(&Tested).await;
}
