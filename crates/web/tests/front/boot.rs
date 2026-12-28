// SPDX-License-Identifier: Apache-2.0
//! What the app is told before its first screen, in the page and on request.

use std::collections::BTreeMap;
use std::sync::Arc;

use axum::Router;
use ever_pinler_core::async_trait;
use ever_pinler_core::id::WorkspaceId;
use ever_pinler_http::ApiResult;
use ever_pinler_web::{Arrivals, DemoRole, DemoTerms, Legal, SignIn};
use serde_json::{Value, json};

use crate::support::{Answer, KEY, ask, door, folder, request, write};

async fn told(app: &Router, path: &str, cookie: &str) -> Answer {
    ask(app, request("GET", path).header("cookie", cookie)).await
}

/// The document in a page, as the browser reads it.
fn in_page(page: &str) -> Value {
    let (_, rest) = page.split_once("id=\"pinler-boot\">").expect("an element");
    let (document, _) = rest.split_once("</script>").expect("its end");
    serde_json::from_str(document).expect("a document")
}

#[tokio::test]
async fn every_kind_of_session_is_told_apart() {
    let app = door(&folder("sessions")).into_router();
    let role = |role| json!({ "role": role });
    let end = json!({ "expiresAt": "2030-01-02T03:04:05Z" });
    for (cookie, session, member, visitor) in [
        ("other=1", "none", Value::Null, Value::Null),
        (KEY, "key", Value::Null, Value::Null),
        ("session=program", "key", Value::Null, Value::Null),
        ("session=demo", "key", Value::Null, Value::Null),
        ("session=owner", "local", role("owner"), Value::Null),
        ("session=account", "account", role("editor"), Value::Null),
        ("session=visitor", "account", role("editor"), end),
    ] {
        let answer = told(&app, "/api/boot", cookie).await;
        assert_eq!(answer.header("cache-control"), "no-store");
        let boot = answer.json();
        assert_eq!(boot["session"], session, "{cookie}");
        assert_eq!(boot["member"], member, "{cookie}");
        assert_eq!(boot["visitor"], visitor, "{cookie}");
        let opened_in = (session != "none").then(|| json!("acme"));
        assert_eq!(boot.get("workspace"), opened_in.as_ref(), "{cookie}");
        let page = told(&app, "/reports", cookie).await;
        assert_eq!(in_page(&page.text), boot, "{cookie}");
        assert!(!format!("{}{}", answer.text, page.text).contains("a-key-nobody"));
    }
}

/// Somebody who tries a role reads which one it is, when its data is replaced and where an account is made. Nobody else
/// is in the demo, an operator with a key of their own neither.
#[tokio::test]
async fn a_role_of_the_demo_hears_that_it_is_in_one() {
    let mut door = door(&folder("demo"));
    door.boot.sign_in.demo_roles = vec![DemoRole {
        id: "founder".to_owned(),
        label: "Founder".to_owned(),
    }];
    door.boot.demo = Some(DemoTerms {
        reset_hours: 6,
        sign_up_url: "https://app.example.com/account/sign-in?mode=signup".to_owned(),
    });
    let app = door.into_router();
    let demo = json!({
        "role": "Founder",
        "resetHours": 6,
        "signUpUrl": "https://app.example.com/account/sign-in?mode=signup",
    });
    for (cookie, demo) in [
        ("session=demo", Some(demo)),
        ("other=1", None),
        (KEY, None),
        ("session=program", None),
        ("session=account", None),
        ("session=visitor", None),
    ] {
        let boot = told(&app, "/api/boot", cookie).await.json();
        assert_eq!(boot.get("demo"), demo.as_ref(), "{cookie}");
        let page = told(&app, "/reports", cookie).await;
        assert_eq!(in_page(&page.text).get("demo"), demo.as_ref(), "{cookie}");
    }
    let elsewhere = crate::support::door(&folder("no-demo")).into_router();
    let boot = told(&elsewhere, "/api/boot", "session=demo").await.json();
    assert_eq!(boot.get("demo"), None, "a server that is no demo");
}

/// Work is on its way into every workspace.
struct Always;

#[async_trait]
impl Arrivals for Always {
    async fn awaits(&self, _: WorkspaceId) -> ApiResult<bool> {
        Ok(true)
    }
}

#[tokio::test]
async fn only_a_person_with_an_account_hears_that_their_work_is_still_on_its_way() {
    let settled = door(&folder("arrived")).into_router();
    let boot = told(&settled, "/api/boot", "session=account").await.json();
    assert_eq!(boot.get("movingIn"), None, "nothing is on its way");

    let mut moving = door(&folder("arrivals"));
    moving.boot.arrivals = Arc::new(Always);
    let app = moving.into_router();
    for (cookie, moving) in [
        ("other=1", None),
        (KEY, None),
        ("session=owner", None),
        ("session=visitor", None),
        ("session=account", Some(true)),
    ] {
        let boot = told(&app, "/api/boot", cookie).await.json();
        assert_eq!(
            boot.get("movingIn"),
            moving.map(Value::Bool).as_ref(),
            "{cookie}"
        );
    }
}

#[tokio::test]
async fn the_side_panel_stands_where_this_browser_keeps_it() {
    let app = door(&folder("panel")).into_router();
    let nothing = told(&app, "/api/boot", "other=1").await.json();
    assert_eq!(nothing.get("panel"), None);
    let cookies = "pinler_panel_width=480; pinler_panel=right";
    let kept = told(&app, "/api/boot", cookies).await.json();
    assert_eq!(kept["panel"], json!({ "place": "right", "width": 480 }));
    let page = told(&app, "/reports", cookies).await;
    assert_eq!(in_page(&page.text)["panel"], kept["panel"]);
    let wrong = "pinler_panel=top; pinler_panel_width=9000";
    let wrong = told(&app, "/api/boot", wrong).await.json();
    assert_eq!(
        wrong.get("panel"),
        None,
        "a place or width the frame has not"
    );
}

#[tokio::test]
async fn a_module_that_is_off_for_the_workspace_is_named_as_one_that_is_off() {
    let app = door(&folder("modules")).into_router();
    let nobody = ask(&app, request("GET", "/api/boot")).await.json();
    assert_eq!(nobody["modules"], json!(["notes", "words"]));
    assert_eq!(nobody["modulesOff"], json!([]));
    let somebody = told(&app, "/api/boot", "session=owner").await.json();
    assert_eq!(somebody["modules"], json!(["words"]));
    assert_eq!(somebody["modulesOff"], json!(["notes"]));
}

#[tokio::test]
async fn the_ways_to_sign_in_and_the_source_are_those_of_the_installation() {
    let nothing = json!({
        "methods": { "everId": false, "emailPassword": false, "magicLink": false, "social": [] },
        "launchAddress": false,
        "legal": {},
        "demoRoles": [],
    });
    let app = door(&folder("plain")).into_router();
    let boot = ask(&app, request("GET", "/api/boot")).await.json();
    assert_eq!(boot["signIn"], nothing);
    assert_eq!(boot["sourceOffer"], false);

    let folder = folder("offering");
    std::fs::create_dir_all(folder.join("source")).expect("a folder");
    write(&folder, "source/ever-pinler-source.tar.gz", "the source");
    let terms = "https://example.com/terms?x=</script><script>";
    let mut door = door(&folder);
    door.boot.sign_in = SignIn {
        launch_address: true,
        legal: Legal {
            terms: Some(terms.parse().expect("an address")),
            privacy: None,
        },
        ..SignIn::default()
    };
    let page = ask(&door.into_router(), request("GET", "/")).await;
    let boot = in_page(&page.text);
    assert_eq!(boot["sourceOffer"], true);
    assert_eq!(boot["signIn"]["launchAddress"], true);
    let shown = boot["signIn"]["legal"]["terms"].as_str();
    assert!(shown.is_some_and(|shown| shown.starts_with("https://example.com/terms")));
}

#[tokio::test]
async fn the_other_ever_apps_are_named_only_where_the_installation_links_to_them() {
    let plain = door(&folder("no-apps")).into_router();
    let boot = ask(&plain, request("GET", "/api/boot")).await.json();
    assert_eq!(boot.get("everApps"), None);

    let mut door = door(&folder("ever-apps"));
    door.boot.ever_apps = BTreeMap::from([
        (
            "platform".to_owned(),
            "https://platform.example.com".parse().expect("an address"),
        ),
        (
            "works".to_owned(),
            "https://works.example.com/start"
                .parse()
                .expect("an address"),
        ),
    ]);
    let app = door.into_router();
    let page = ask(&app, request("GET", "/")).await;
    let apps = json!({
        "platform": "https://platform.example.com/",
        "works": "https://works.example.com/start",
    });
    assert_eq!(in_page(&page.text)["everApps"], apps);
    let signed_in = told(&app, "/api/boot", "session=account").await.json();
    assert_eq!(signed_in["everApps"], apps);
}

#[tokio::test]
async fn somebody_who_left_the_workspace_they_chose_is_in_their_own_again() {
    let app = door(&folder("left")).into_router();
    let forgotten = "pinler_workspace=; Path=/; Expires=Thu, 01 Jan 1970 00:00:00 GMT";
    for path in ["/api/boot", "/reports"] {
        let answer = told(&app, path, "session=left").await;
        assert_eq!(answer.status, 200, "{path}");
        assert_eq!(answer.header("set-cookie"), forgotten, "{path}");
        assert!(answer.text.contains(r#""session":"account""#), "{path}");
        let others = told(&app, path, "session=account").await;
        assert_eq!(others.header("set-cookie"), "", "{path}");
    }
}

#[tokio::test]
async fn when_nobody_can_say_who_it_is_the_page_comes_without_the_document() {
    let app = door(&folder("broken")).into_router();
    let answer = told(&app, "/api/boot", "session=broken").await;
    assert_eq!(answer.refusal(), (503, "Not now.".to_owned()));
    let page = told(&app, "/", "session=broken").await;
    assert_eq!(page.status, 200);
    assert!(!page.text.contains("pinler-boot"), "{}", page.text);
}
