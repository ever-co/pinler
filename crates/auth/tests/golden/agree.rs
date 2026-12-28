// SPDX-License-Identifier: Apache-2.0
//! A list of what somebody may call, such as the agent tools, offers exactly what the guard lets them call.

use axum::Router;
use axum::body::Body;
use axum::http::{Request, StatusCode};
use ever_pinler_auth::native::NativeSignIn;
use ever_pinler_auth::{CredentialProvider as _, Permits};
use ever_pinler_core::access::AccessRule;
use tokio::runtime::Runtime;
use tower::ServiceExt as _;

use crate::routes;
use crate::world::World;

/// One credential of every kind, as the file writes them.
const CALLERS: [Option<&str>; 10] = [
    None,
    Some("Bearer <operator-key:acme>"),
    Some("Bearer <key:read>"),
    Some("Bearer <key:research>"),
    Some("PinlerSession <session:owner>"),
    Some("PinlerSession <session:editor>"),
    Some("PinlerSession <session:viewer>"),
    Some("PinlerSession <session:visitor>"),
    Some("Bearer <demo-key:founder>"),
    Some("Bearer <operator-key:globex>"),
];

/// One server of the file, asked both ways.
struct Asked {
    world: World,
    router: Router,
    provider: NativeSignIn,
    permits: Permits,
}

impl Asked {
    fn of(server: &'static str) -> Self {
        let world = World::of(server);
        Self {
            router: routes::behind(&world.guard()),
            provider: world.provider(),
            permits: world.permits(),
            world,
        }
    }

    /// Whether the guard lets this caller call the route.
    async fn guard_lets(&self, route: &str, method: &str, sent: Option<&str>) -> bool {
        let mut request = Request::builder().method(method).uri(format!("/{route}"));
        if let Some(sent) = sent {
            request = request.header("authorization", self.world.filled(sent));
        }
        let request = request.body(Body::empty()).expect("a request");
        let answer = self.router.clone().oneshot(request).await;
        answer.expect("an answer").status() == StatusCode::OK
    }

    /// Whether the list says this caller may call an operation with this rule.
    async fn list_offers(&self, rule: &AccessRule, method: &str, sent: Option<&str>) -> bool {
        let mut request = Request::builder().method(method);
        if let Some(sent) = sent {
            request = request.header("authorization", self.world.filled(sent));
        }
        let (parts, ()) = request.body(()).expect("a request").into_parts();
        let found = self.provider.resolve(&parts, &rule.credential).await;
        let Ok(caller) = found else {
            return false;
        };
        let changes = method != "GET";
        self.permits
            .may_call(rule, changes, caller.as_ref())
            .is_ok()
    }
}

#[test]
fn the_list_and_the_guard_agree_for_every_operation_and_every_kind_of_caller() {
    let runtime = Runtime::new().expect("a runtime");
    let mut compared = 0;
    for server in ["accounts", "demo"] {
        let asked = Asked::of(server);
        for (route, rule) in routes::rules() {
            for method in ["GET", "POST"] {
                for sent in CALLERS {
                    let lets = runtime.block_on(asked.guard_lets(&route, method, sent));
                    let offers = runtime.block_on(asked.list_offers(&rule, method, sent));
                    assert_eq!(offers, lets, "{server} {method} {route} {sent:?}");
                    compared += 1;
                }
            }
        }
    }
    assert!(compared > 300, "{compared}");
}
