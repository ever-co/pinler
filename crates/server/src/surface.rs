// SPDX-License-Identifier: Apache-2.0
//! Which part of a server answers a request. Several parts may share an address; the name in the request decides then,
//! and where no part has a name of its own, the path.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use axum::Router;
use axum::extract::{Request, State};
use axum::http::header;
use axum::http::uri::Authority;
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use ever_pinler_http::no_operation;
use tower::ServiceExt as _;
use url::Url;

use crate::config::PublicAddresses;

/// A part of a server that answers requests.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) enum Surface {
    Api,
    Web,
    Mcp,
}

/// The routes of each part.
#[derive(Clone)]
pub(crate) struct Surfaces {
    pub api: Router,
    pub web: Router,
    pub mcp: Router,
}

/// The first part of every path that is not an address of the web app. Where nothing answers one of these, the answer
/// is 404 and never the entry page. The last four belong to whoever runs the server, who reaches them elsewhere.
const NOT_OF_THE_APP: [&str; 8] = [
    "v1",
    "openapi.yaml",
    "openapi.json",
    "mcp",
    "health",
    "metrics",
    "ready",
    "version",
];

/// Parts that answer at the same name.
#[derive(Clone)]
struct Door {
    parts: BTreeSet<Surface>,
    surfaces: Arc<Surfaces>,
}

#[derive(Clone)]
struct Doors {
    named: Arc<BTreeMap<String, Door>>,
    other: Door,
}

/// The routes of one address with these parts.
pub(crate) fn router(
    parts: &BTreeSet<Surface>,
    surfaces: &Arc<Surfaces>,
    public: &PublicAddresses,
) -> Router {
    let door = |parts| Door {
        parts,
        surfaces: surfaces.clone(),
    };
    let names = names(parts, public);
    let doors = Doors {
        named: Arc::new(
            names
                .into_iter()
                .map(|(name, at)| (name, door(at)))
                .collect(),
        ),
        other: door(parts.clone()),
    };
    Router::new()
        .route("/health", get(health).fallback(no_operation))
        .fallback(through_a_door)
        .with_state(doors)
}

/// The process answers. Nothing else is looked at, so a database that is away does not stop every copy of the server.
pub(crate) async fn health() -> impl IntoResponse {
    axum::Json(serde_json::json!({ "status": "ok" }))
}

/// The parts behind each public name. The web app also stands for the parts that have no name of their own.
fn names(
    parts: &BTreeSet<Surface>,
    public: &PublicAddresses,
) -> BTreeMap<String, BTreeSet<Surface>> {
    let surfaces = [
        (Surface::Api, &public.api),
        (Surface::Web, &public.web),
        (Surface::Mcp, &public.mcp),
    ];
    let mut names: BTreeMap<String, BTreeSet<Surface>> = BTreeMap::new();
    let here = surfaces
        .into_iter()
        .filter(|(part, _)| parts.contains(part));
    for (part, address) in here.clone() {
        if let Some(name) = address.as_ref().and_then(name_of) {
            names.entry(name).or_default().insert(part);
        }
    }
    let nameless = here.filter(|(_, address)| address.is_none());
    let nameless: BTreeSet<Surface> = nameless.map(|(part, _)| part).collect();
    for at in names.values_mut().filter(|at| at.contains(&Surface::Web)) {
        at.extend(&nameless);
    }
    names
}

/// The name in an address as a request carries it: with its port, unless that is the usual one.
fn name_of(address: &Url) -> Option<String> {
    let host = address.host_str()?;
    let port = address.port().map(|port| format!(":{port}"));
    Some(format!("{host}{}", port.unwrap_or_default()))
}

/// The name a request asks for, as [`name_of`] writes it.
pub(crate) fn asked_name(request: &Request) -> Option<String> {
    let in_address = request.uri().authority().cloned();
    let in_header = || {
        let host = request.headers().get(header::HOST)?;
        Authority::try_from(host.as_bytes()).ok()
    };
    let name = in_address.or_else(in_header)?;
    let usual = matches!(name.port_u16(), None | Some(80 | 443));
    let host = name.host().to_ascii_lowercase();
    match name.port_u16() {
        Some(port) if !usual => Some(format!("{host}:{port}")),
        _ => Some(host),
    }
}

async fn through_a_door(State(doors): State<Doors>, request: Request) -> Response {
    let named = asked_name(&request).and_then(|name| doors.named.get(&name));
    named.unwrap_or(&doors.other).answer(request).await
}

impl Door {
    async fn answer(&self, request: Request) -> Response {
        let router = match self.part_for(request.uri().path()) {
            Some(Surface::Api) => &self.surfaces.api,
            Some(Surface::Web) => &self.surfaces.web,
            Some(Surface::Mcp) => &self.surfaces.mcp,
            None => return no_operation(request).await.into_response(),
        };
        match router.clone().oneshot(request).await {
            Ok(answer) => answer,
            Err(never) => match never {},
        }
    }

    fn part_for(&self, path: &str) -> Option<Surface> {
        let first = path.trim_start_matches('/').split('/').next();
        let first = first.unwrap_or_default();
        let of_the_part = match first {
            "v1" | "openapi.yaml" | "openapi.json" => Some(Surface::Api),
            "mcp" | ".well-known" => Some(Surface::Mcp),
            _ => None,
        };
        if let Some(part) = of_the_part.filter(|part| self.parts.contains(part)) {
            return Some(part);
        }
        let web = self.parts.contains(&Surface::Web);
        if web {
            return (!NOT_OF_THE_APP.contains(&first)).then_some(Surface::Web);
        }
        self.parts.first().copied()
    }
}

#[cfg(test)]
mod tests {
    use axum::body::{Body, to_bytes};
    use axum::http::StatusCode;

    use super::*;

    fn says(name: &'static str) -> Router {
        Router::new().fallback(move || async move { name })
    }

    fn at(parts: &[Surface], public: &PublicAddresses) -> Router {
        let surfaces = Surfaces {
            api: says("api"),
            web: says("web"),
            mcp: says("mcp"),
        };
        let parts = parts.iter().copied().collect();
        router(&parts, &Arc::new(surfaces), public)
    }

    async fn ask(router: &Router, host: &str, path: &str) -> String {
        let asked = Request::builder().uri(path).header("host", host);
        let asked = asked.body(Body::empty()).expect("a request");
        let answer = router.clone().oneshot(asked).await.expect("an answer");
        if answer.status() == StatusCode::NOT_FOUND {
            return "nothing".to_owned();
        }
        let body = to_bytes(answer.into_body(), 4096).await.expect("a body");
        String::from_utf8(body.to_vec()).expect("a text")
    }

    fn public(web: Option<&str>, api: Option<&str>, mcp: Option<&str>) -> PublicAddresses {
        let url = |text: Option<&str>| text.map(|text| text.parse().expect("an address"));
        PublicAddresses {
            web: url(web),
            api: url(api),
            mcp: url(mcp),
        }
    }

    const EVERY: [Surface; 3] = [Surface::Api, Surface::Web, Surface::Mcp];

    #[tokio::test]
    async fn without_names_the_path_decides() {
        let router = at(&EVERY, &public(None, None, None));
        for (path, part) in [
            ("/", "web"),
            ("/reports/v1", "web"),
            ("/v1/runs", "api"),
            ("/openapi.yaml", "api"),
            ("/mcp", "mcp"),
            ("/health", "{\"status\":\"ok\"}"),
            ("/api/v1/runs", "web"),
        ] {
            assert_eq!(ask(&router, "127.0.0.1:4311", path).await, part, "{path}");
        }
    }

    #[tokio::test]
    async fn a_name_decides_before_the_path() {
        let names = public(
            Some("https://app.example.com"),
            Some("https://api.example.com"),
            Some("https://mcp.example.com/mcp"),
        );
        let router = at(&EVERY, &names);
        for (host, path, part) in [
            ("api.example.com", "/", "api"),
            ("API.example.com:443", "/v1/runs", "api"),
            ("mcp.example.com", "/", "mcp"),
            ("app.example.com", "/runs", "web"),
            ("app.example.com", "/v1/runs", "nothing"),
            ("app.example.com", "/mcp", "nothing"),
            ("10.0.0.7:4311", "/v1/runs", "api"),
        ] {
            assert_eq!(ask(&router, host, path).await, part, "{host}{path}");
        }
    }

    #[tokio::test]
    async fn the_app_stands_for_what_has_no_name() {
        let names = public(Some("http://localhost:4311"), None, None);
        let router = at(&EVERY, &names);
        assert_eq!(ask(&router, "localhost:4311", "/v1/runs").await, "api");
        assert_eq!(ask(&router, "localhost:4311", "/mcp").await, "mcp");
    }

    #[tokio::test]
    async fn what_is_private_is_nowhere_in_public() {
        let names = public(Some("https://app.example.com"), None, None);
        let router = at(&EVERY, &names);
        for host in ["app.example.com", "other.example.com"] {
            for path in ["/metrics", "/ready", "/version", "/metrics/x", "//metrics"] {
                assert_eq!(ask(&router, host, path).await, "nothing", "{host}{path}");
            }
        }
    }

    #[tokio::test]
    async fn a_part_alone_answers_everything_but_the_app_keeps_its_rules() {
        let nobody = public(None, None, None);
        assert_eq!(ask(&at(&[Surface::Api], &nobody), "x", "/any").await, "api");
        let web = at(&[Surface::Web], &nobody);
        assert_eq!(ask(&web, "x", "/v1/runs").await, "nothing");
        assert_eq!(ask(&web, "x", "/runs").await, "web");
    }
}
