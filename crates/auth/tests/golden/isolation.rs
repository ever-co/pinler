// SPDX-License-Identifier: Apache-2.0
//! No credential of one workspace reaches another: whatever workspace a request names, in the header of a program or in
//! the cookie of a browser, a key stays where it works and a person lands in their own workspace or in one they joined.

use axum::Router;
use axum::body::Body;
use axum::http::Request;
use ever_pinler_auth::WORKSPACE_COOKIE;
use ever_pinler_auth::native::WORKSPACE_HEADER;
use ever_pinler_core::access::AccessRule;
use ever_pinler_http::{AppAddress, FromBrowser};
use tokio::runtime::Runtime;
use tower::ServiceExt as _;

use crate::routes::{self, Put};
use crate::world::{SERVERS, World};

/// The route a browser calls through the web app.
const BROWSER_ROUTE: &str = "probe/browser";

/// How a request names its credential and the workspace it asks for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Way {
    /// A program: the credential in `Authorization`, the workspace in its header.
    Header,
    /// A browser: the session and the chosen workspace in cookies, through the web app.
    Cookie,
}

fn request(credential: &str, named: Option<&str>, way: Way) -> Request<Body> {
    let request = match way {
        Way::Header => {
            let request = Request::get("/probe/plain").header("authorization", credential);
            match named {
                Some(named) => request.header(WORKSPACE_HEADER, named),
                None => request,
            }
        }
        Way::Cookie => {
            let session = credential
                .strip_prefix("PinlerSession ")
                .unwrap_or(credential);
            let chosen = named.map(|named| format!("; {WORKSPACE_COOKIE}={named}"));
            let chosen = chosen.unwrap_or_default();
            let cookies = format!("pinler-id.session_token={session}{chosen}");
            Request::get(format!("/{BROWSER_ROUTE}")).header("cookie", cookies)
        }
    };
    let (mut parts, body) = request.body(Body::empty()).expect("a request").into_parts();
    if way == Way::Cookie {
        FromBrowser::mark(&mut parts, &AppAddress(None));
    }
    Request::from_parts(parts, body)
}

/// Where a request lands: the name of its workspace, or nowhere when it is refused.
async fn lands(router: &Router, credential: &str, named: Option<&str>, way: Way) -> Option<String> {
    let answer = router
        .clone()
        .oneshot(request(credential, named, way))
        .await
        .expect("a router always answers");
    let Put(principal) = answer.extensions().get::<Put>().cloned()?;
    principal.map(|principal| principal.workspace.name.as_str().to_owned())
}

/// What is wrong with the workspaces one credential reaches on one server, and how often it rightly moved.
async fn reaches(
    world: &World,
    router: &Router,
    (credential, person): (&str, Option<&str>),
    way: Way,
) -> (Vec<String>, usize) {
    let home = lands(router, credential, None, way).await;
    let mut wrong = Vec::new();
    let mut moved = 0;
    for named in world.workspace_names() {
        let Some(landed) = lands(router, credential, Some(&named), way).await else {
            continue;
        };
        let allowed = match person {
            Some(person) => landed == named && world.works_in(person).contains(&landed),
            None => false,
        };
        if Some(&landed) == home.as_ref() {
            continue;
        }
        if allowed {
            moved += 1;
        } else {
            let who = person.unwrap_or("a key");
            wrong.push(format!(
                "{who} asked for {named} by {way:?} and works in {landed}"
            ));
        }
    }
    (wrong, moved)
}

#[test]
fn no_credential_of_one_workspace_reaches_another() {
    let runtime = Runtime::new().expect("a runtime");
    let mut wrong = Vec::new();
    let mut moved = [0, 0];
    for server in SERVERS
        .into_iter()
        .filter(|server| *server != "failing-store")
    {
        let world = World::of(server);
        let mut rules = routes::rules();
        rules.push((
            BROWSER_ROUTE.to_owned(),
            AccessRule::signed_in().browser_too(),
        ));
        let router = routes::behind_these(&world.guard(), rules);
        for (credential, person) in world.credentials() {
            let ways = if person.is_some() {
                &[Way::Header, Way::Cookie][..]
            } else {
                &[Way::Header][..]
            };
            for (count, way) in ways.iter().enumerate() {
                let one = (credential.as_str(), person);
                let (found, went) = runtime.block_on(reaches(&world, &router, one, *way));
                wrong.extend(found.into_iter().map(|one| format!("{server}: {one}")));
                moved[count] += went;
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    assert!(
        moved[0] > 0,
        "nobody of the file went into a second workspace by the header"
    );
    assert!(
        moved[1] > 0,
        "nobody of the file went into a second workspace by the cookie"
    );
}
