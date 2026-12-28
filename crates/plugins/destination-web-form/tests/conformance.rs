// SPDX-License-Identifier: Apache-2.0
//! The plugin passes the suite of its contract over a made-up directory: a page that shows the product, one that shows
//! another, one that is gone and one that cannot be read.
#![expect(clippy::panic, reason = "a test stops where it fails")]

use std::sync::Arc;

use ever_pinler_destination_api::testing::conformance::{self, Bench, Case, Cases, World};
use ever_pinler_destination_api::testing::made_up::{self, change, playbook, read, send, target};
use ever_pinler_destination_api::{
    CheckAsked, DestinationMethod, HandoffAsked, PreparedChange, ProductLink, Question, Receipt,
    ReceiptAsked, Refused, Reply, Standing, Stands, TargetRead,
};
use ever_pinler_destinations::methods::FormMethod;
use ever_pinler_plugin_api::manifest::Manifest;
use ever_pinler_plugin_api::plugin::Plugin as _;
use ever_pinler_plugin_destination_web_form::WebForms;
use serde_json::{Value, json};

const SITE: &str = "https://directory.example.com";
const FORM: &str = "https://directory.example.com/submit";
const API: &str = "https://directory.example.com/docs/api";

/// The pages of the directory.
struct Directory;

impl World for Directory {
    fn answer(&self, question: &Question) -> Reply {
        let Question::Call { input, .. } = question else {
            panic!("it reads pages through their contract: {question:?}");
        };
        let expected = json!([SITE, ["pg-bridge"], ["https://pg-bridge.example.com"]]);
        let asked = json!([input["site"], input["terms"], input["addresses"]]);
        assert_eq!(asked, expected);
        let link = json!({ "href": "https://pg-bridge.example.com", "rel": ["nofollow"] });
        Ok(
            match input["url"].as_str().and_then(|url| url.rsplit('/').next()) {
                Some("shown") => {
                    json!({ "state": "found", "mentions": true, "link": link, "indexable": true })
                }
                Some("another") => json!({ "state": "found", "mentions": false }),
                Some("gone") => json!({ "state": "gone", "mentions": false }),
                _ => json!({ "state": "unreadable", "mentions": false }),
            },
        )
    }

    fn changes(&self, _: &Question) -> bool {
        false
    }
}

fn by_form() -> PreparedChange {
    change("web-form", &json!({ "form": { "url": FORM } }))
}

fn by_agent() -> PreparedChange {
    let route = json!({ "kind": "rest", "docs": API, "url": null, "draftOnly": true });
    change("agent-api", &json!({ "agent": { "routes": [route] } }))
}

fn check(kind: &str, page: &str) -> CheckAsked {
    read(json!({
        "change": by_form(),
        "receipt": { "kind": kind, "url": format!("{SITE}/{page}") },
        "site": SITE,
        "product": {
            "name": "Pg Bridge",
            "terms": ["pg-bridge"],
            "addresses": ["https://pg-bridge.example.com"],
        },
        "heard": [],
    }))
}

fn receipt(
    name: &'static str,
    change: PreparedChange,
    url: &str,
    came: Result<Value, &str>,
) -> Case<ReceiptAsked, Result<Receipt, Refused>> {
    made_up::receipt(name, change, url, Some(SITE), came)
}

fn cases() -> Cases {
    let https = "Give the https address of the listing or of the confirmation page.";
    let listing = |url: &str| Ok(json!({ "kind": "listing", "url": url }));
    let shown = format!("{SITE}/shown");
    let link = ProductLink {
        href: "https://pg-bridge.example.com".to_owned(),
        rel: vec!["nofollow".to_owned()],
    };
    let listed = Standing {
        link: Some(Some(link)),
        indexable: Some(true),
        ..Standing::at(Stands::Listed).reason("shown").url(&shown)
    };
    let gone = Standing::at(Stands::Missing)
        .reason("missing")
        .url(format!("{SITE}/gone"))
        .note("The listing page does not exist yet.");
    let another = "The listing page does not mention Pg Bridge.";
    let unreadable = "Pinler could not read the listing page. It tries again later.";
    let sent_form = "Pinler follows pull requests, issues and listing pages. Record the listing page once the destination shows it.";
    let form_steps = json!({
        "steps": [
            format!("Open {FORM} in the person's own browser and fill it in from the prepared entry and the profile."),
            "Let the person submit the form.",
            "Call record_submission_result with the listing or confirmation address.",
        ],
        "link": FORM,
    });
    let agent_steps = json!({
        "steps": [
            "Show the person the prepared entry and ask them to confirm this one submission. Without their yes, stop here.",
            format!("Call the rest route at {API} with the person's own key, as {API} describes it. It makes a draft the person confirms on the site."),
            "Call record_submission_result with the listing or confirmation address.",
        ],
        "link": null,
    });
    let by_a_form = playbook(&json!({ "method": "web-form" }));
    Cases {
        targets: vec![Case::new(
            "a form shows nothing before",
            target(&by_a_form, "pg-bridge"),
            TargetRead::default(),
        )],
        receipts: vec![
            receipt("the listing", by_form(), &shown, listing(&shown)),
            receipt(
                "the page of the form",
                by_form(),
                FORM,
                Ok(json!({ "kind": "form", "url": FORM })),
            ),
            receipt(
                "no https",
                by_form(),
                "http://directory.example.com/a",
                Err(https),
            ),
            receipt("by an agent", by_agent(), &shown, listing(&shown)),
            receipt("no address", by_agent(), "sent", Err(https)),
        ],
        handoffs: vec![
            Case::new(
                "a form",
                HandoffAsked { change: by_form() },
                read(form_steps),
            ),
            Case::new(
                "a route",
                HandoffAsked { change: by_agent() },
                read(agent_steps),
            ),
        ],
        not_sent: Some(send(by_form(), "pinler/add-pg-bridge")),
        checks: vec![
            Case::new("shown", check("listing", "shown"), listed),
            Case::new("gone", check("listing", "gone"), gone),
            Case::new(
                "another product",
                check("listing", "another"),
                Standing::at(Stands::Unknown).note(another),
            ),
            Case::new(
                "a page that does not answer",
                check("listing", "slow"),
                Standing::at(Stands::Unknown).note(unreadable),
            ),
            Case::new(
                "only the form was sent",
                check("form", "submit"),
                Standing::at(Stands::NotFollowed).note(sent_form),
            ),
        ],
        ..Cases::default()
    }
}

/// The plugin with the other side of the suite.
struct Tested;

impl Bench for Tested {
    fn manifest(&self) -> Manifest {
        WebForms.manifest()
    }

    fn method(&self) -> Arc<dyn DestinationMethod> {
        Arc::new(FormMethod)
    }

    fn world(&self) -> Arc<dyn World> {
        Arc::new(Directory)
    }

    fn cases(&self) -> Cases {
        cases()
    }
}

#[tokio::test]
async fn it_keeps_the_rules_of_a_way_into_a_destination() {
    conformance::method(&Tested).await;
}
