// SPDX-License-Identifier: Apache-2.0
//! What the pages of the app host may load and run.

use axum::Router;
use axum::response::{Html, IntoResponse as _};
use axum::routing::get as on_get;
use ever_pinler_http::Nonce;

use crate::support::{Answer, door, folder, get, write};

const POLICY: &str = "content-security-policy";

/// The page of a module that works with scripts off, and one with a policy of its own.
fn app(name: &str) -> Router {
    let folder = folder(name);
    write(&folder, "icon.svg", "<svg/>");
    let mut door = door(&folder);
    let listed = |nonce: Nonce| async move {
        Html(format!(
            "<h1>Listed</h1><style nonce=\"{}\"></style>",
            nonce.as_str()
        ))
    };
    let own = || async { ([(POLICY, "default-src 'none'")], Html("alone")).into_response() };
    door.pages = Router::new()
        .route("/listed/{id}", on_get(listed))
        .route("/alone", on_get(own));
    door.into_router()
}

fn nonce(answer: &Answer) -> String {
    let (_, rest) = answer
        .header(POLICY)
        .split_once("script-src 'self' 'nonce-")
        .expect("a nonce");
    rest.split_once('\'').expect("its end").0.to_owned()
}

#[tokio::test]
async fn a_page_names_a_new_nonce_every_time() {
    let app = app("nonce");
    let (first, second) = (get(&app, "/").await, get(&app, "/").await);
    assert_ne!(nonce(&first), nonce(&second));
    assert!(nonce(&first).len() >= 22, "{first:?}");
    let policy = first.header(POLICY);
    for rule in ["default-src 'self'", "object-src 'none'", "base-uri 'self'"] {
        assert!(policy.contains(rule), "{policy}");
    }
    assert!(!policy.contains("script-src 'self' 'unsafe"), "{policy}");
}

#[tokio::test]
async fn the_page_of_a_module_has_the_nonce_of_its_answer_and_may_bring_its_own_policy() {
    let app = app("pages");
    let listed = get(&app, "/listed/7").await;
    let expected = format!(
        "<h1>Listed</h1><style nonce=\"{}\"></style>",
        nonce(&listed)
    );
    assert_eq!(listed.text, expected);
    let alone = get(&app, "/alone").await;
    assert_eq!(alone.header(POLICY), "default-src 'none'");
}

#[tokio::test]
async fn the_pages_where_one_step_changes_the_workspace_may_not_be_shown_in_a_frame() {
    let app = app("frames");
    for path in [
        "/start",
        "/start/",
        "/start?prompt=x",
        "/join",
        "/join/",
        "//join",
        "/join?mode=signup",
        "/Join",
        "/START/",
    ] {
        let page = get(&app, path).await;
        assert_eq!(page.header("x-frame-options"), "DENY", "{path}");
        assert!(page.header(POLICY).ends_with("frame-ancestors 'none'"));
    }
    for path in ["/", "/started", "/joined", "/listed/7"] {
        let page = get(&app, path).await;
        assert_eq!(page.header("x-frame-options"), "", "{path}");
        assert!(!page.header(POLICY).contains("frame-ancestors"), "{path}");
    }
}

/// The token of a link that sets a new password or opens a report stands in the address of its page; no request of the
/// page sends it.
#[tokio::test]
async fn a_page_with_a_token_in_its_address_names_no_referrer() {
    let app = app("referrer");
    for path in [
        "/reset-password",
        "/reset-password/",
        "/reset-password?token=t",
        "//reset-password?token=t",
        "/shared/agency/7",
        "/Reset-Password",
        "/SHARED/agency/7",
    ] {
        let page = get(&app, path).await;
        assert_eq!(page.header("referrer-policy"), "no-referrer", "{path}");
    }
    for path in ["/", "/start", "/listed/7"] {
        let page = get(&app, path).await;
        assert_eq!(page.header("referrer-policy"), "", "{path}");
    }
}

#[tokio::test]
async fn no_search_engine_lists_a_report_or_a_shared_page() {
    let app = app("robots");
    for path in [
        "/print/outreach/harbor-cafe",
        "/print/submissions/harbor-cafe",
        "/shared/submissions/harbor-cafe",
        "/Print/submissions/harbor-cafe",
    ] {
        let answer = get(&app, path).await;
        assert_eq!(answer.header("x-robots-tag"), "noindex, nofollow", "{path}");
    }
    for path in ["/", "/projects/harbor-cafe/mentions", "/start", "/printed"] {
        let answer = get(&app, path).await;
        assert_eq!(answer.header("x-robots-tag"), "", "{path}");
    }
}

#[tokio::test]
async fn what_is_no_page_has_no_policy() {
    let app = app("no-page");
    for path in ["/icon.svg", "/api/boot", "/missing.js"] {
        assert_eq!(get(&app, path).await.header(POLICY), "", "{path}");
    }
}
