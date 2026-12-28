// SPDX-License-Identifier: Apache-2.0
//! The workspace whose modules a person switches off and on again, and the days that pass for it.

use axum::http::{Method, StatusCode};
use ever_pinler_api::compose;
use ever_pinler_core::name::ModuleId;
use ever_pinler_core::principal::Principal;
use ever_pinler_plugin_answer_fake::AnswerFake;
use ever_pinler_plugin_research_fake::ResearchFake;
use ever_pinler_plugin_site_source_fake::{FakeSource, SiteSourceFake};
use ever_pinler_site_source_api::Day;
use ever_pinler_test_utils::{operator_of, two_workspaces};
use serde_json::{Value, json};
use time::Duration;

use crate::server::{Pages, Server};

/// The server with a made-up supplier for each thing its modules ask, and the operator of the workspace.
pub(super) struct Watched {
    pub(super) server: Server,
    site: FakeSource,
    owner: Principal,
}

impl Watched {
    /// Starts it beside other sites with these pages. The workspace can connect this made-up site.
    pub(super) async fn start(pages: Pages, site: &str, variables: &[(&str, &str)]) -> Self {
        let site = FakeSource::from_file(site).expect("a made-up site");
        let registry = compose()
            .plugin(SiteSourceFake(site.clone()))
            .plugin(AnswerFake::built_in().expect("made-up engines"))
            .plugin(ResearchFake::built_in("metered-sample").expect("a made-up supplier"));
        let watched = Self {
            server: Server::start_beside(pages, &registry, variables).await,
            site,
            owner: operator_of(&two_workspaces()[0]),
        };
        watched.show_today();
        watched
    }

    fn show_today(&self) {
        self.site.set_today(Day(self.server.now().date()));
    }

    /// What an operation answers that does what it was asked.
    pub(super) async fn done(&self, method: Method, path: &str, body: Option<Value>) -> Value {
        let asked = format!("{method} {path} with {body:?}");
        let (status, answer) = self.server.ask(&self.owner, (method, path), body).await;
        assert!(status.is_success(), "{asked}: {status} {answer}");
        answer
    }

    /// Switches a module for the workspace. False: it is on for everybody.
    pub(super) async fn switch(&self, module: &ModuleId, on: bool) -> bool {
        let path = format!("/v1/platform/modules/{module}");
        let asked = (Method::PATCH, path.as_str());
        let body = json!({ "on": on });
        let (status, answer) = self.server.ask(&self.owner, asked, Some(body)).await;
        let is_switched = status == StatusCode::OK;
        assert!(
            is_switched || answer["code"] == "always_on",
            "{module}: {status} {answer}"
        );
        is_switched
    }

    /// Lets so many days pass and runs what is due on each of them.
    pub(super) async fn days(&self, days: u32) {
        for _ in 0..days {
            self.server.pass(Duration::DAY);
            self.show_today();
            self.server.work_after(Duration::ZERO).await;
        }
    }
}
