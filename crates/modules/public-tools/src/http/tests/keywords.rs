// SPDX-License-Identifier: Apache-2.0
//! The keyword tool, with a made-up supplier in the place of the operator's.

use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use axum::http::StatusCode;
use ever_pinler_core::contract::{Answer, Call, CallError, Nothing};
use ever_pinler_plugin_api::plugin::not_offered;
use ever_pinler_research_provider_api::{
    KeywordFigures, KeywordOverview, KeywordOverviewRequest, Plan, ResearchProvider, RunRequest,
    RunResult, ServedRun,
};
use serde_json::{Number, Value, json};
use time::Duration;

use super::{HERE, Server, THERE};

const LIMIT: &str = "PINLER_PUBLIC_TOOLS_KEYWORD_DAILY_LIMIT";
const NOT_SET_UP: &str = "Keyword data is not set up on this installation.";

/// A supplier with figures for `time tracking` alone. It writes down what it is asked, and answers nothing but the
/// refusal somebody set.
#[derive(Default)]
struct MadeUp {
    asked: Mutex<Vec<KeywordOverviewRequest>>,
    refusal: Mutex<Option<CallError>>,
    has_no_overview: bool,
}

impl MadeUp {
    fn asked(&self) -> Vec<KeywordOverviewRequest> {
        std::mem::take(&mut *self.asked.lock().expect("a list"))
    }
}

fn figures(keyword: String) -> KeywordFigures {
    let is_known = keyword == "time tracking";
    let whole = |figure: u32| is_known.then(|| Number::from(figure));
    KeywordFigures {
        difficulty: whole(71),
        search_volume: whole(9900),
        competition: is_known.then(|| Number::from_f64(0.41)).flatten(),
        competition_level: is_known.then(|| "MEDIUM".to_owned()),
        cpc: whole(7),
        keyword,
    }
}

#[async_trait]
impl ResearchProvider for MadeUp {
    async fn plan(&self, _: &Call, _: RunRequest) -> Answer<Plan> {
        Err(not_offered("plan"))
    }

    async fn run(&self, _: &Call, _: RunRequest) -> Answer<RunResult> {
        Err(not_offered("run"))
    }

    async fn configured(&self, _: &Call, _: Nothing) -> Answer<bool> {
        Ok(true)
    }

    async fn run_served(&self, _: &Call, _: ServedRun) -> Answer<RunResult> {
        Err(not_offered("run-served"))
    }

    async fn keyword_overview(
        &self,
        _: &Call,
        request: KeywordOverviewRequest,
    ) -> Answer<KeywordOverview> {
        if self.has_no_overview {
            return Err(not_offered("keyword-overview"));
        }
        let request = request.checked()?;
        self.asked.lock().expect("a list").push(request.clone());
        if let Some(refusal) = self.refusal.lock().expect("a refusal").clone() {
            return Err(refusal);
        }
        Ok(KeywordOverview {
            keywords: request.keywords.into_iter().map(figures).collect(),
            cost: Number::from_f64(0.01),
        })
    }
}

/// A server whose operator lets keywords be looked up this often a day.
async fn server(a_day: &str, supplier: &Arc<MadeUp>) -> Server {
    let server = Server::with(&[(LIMIT, a_day)]).await;
    server.with_supplier(Arc::<MadeUp>::clone(supplier))
}

fn tracking() -> Value {
    json!({ "keywords": ["Time tracking", "time tracking "], "market": "GB" })
}

async fn is_available(server: &Server) -> bool {
    let catalogue = server.get("").await;
    let tools = catalogue.body["tools"].as_array().expect("tools");
    let tool = tools.iter().find(|tool| tool["id"] == "keyword-difficulty");
    tool.expect("the tool")["available"] == true
}

#[tokio::test]
async fn each_keyword_is_looked_up_once_and_its_figures_are_shown_as_the_supplier_gave_them() {
    let supplier = Arc::new(MadeUp::default());
    let server = server("5", &supplier).await;
    let keywords = json!([" Time tracking", "salon booking", " ", "time TRACKING\t"]);
    let body = json!({ "keywords": keywords, "market": "GB", "language": "de" });
    let answer = server.post("/keyword-difficulty", body).await;
    assert_eq!(answer.status, StatusCode::OK, "{}", answer.body);
    let unknown = json!({
        "keyword": "salon booking",
        "difficulty": null,
        "searchVolume": null,
        "competition": null,
        "competitionLevel": null,
        "cpc": null,
    });
    let known = json!({
        "keyword": "time tracking",
        "difficulty": 71,
        "searchVolume": 9900,
        "competition": 0.41,
        "competitionLevel": "MEDIUM",
        "cpc": 7,
    });
    let expected = json!({ "market": "GB", "language": "de", "keywords": [known, unknown] });
    assert_eq!(answer.body, expected, "what it cost is not shown");
    let request = KeywordOverviewRequest {
        keywords: vec!["time tracking".to_owned(), "salon booking".to_owned()],
        market: "GB".to_owned(),
        language: "de".to_owned(),
    };
    assert_eq!(supplier.asked(), [request]);

    let body = json!({ "keywords": ["time tracking"] });
    let answer = server.post("/keyword-difficulty", body).await;
    assert_eq!(
        (&answer.body["market"], &answer.body["language"]),
        (&json!("US"), &json!("en"))
    );
}

#[tokio::test]
async fn the_tool_waits_for_an_account_of_the_operator_and_for_a_total_of_the_day() {
    let supplier = Arc::new(MadeUp::default());
    let without_overview = Arc::new(MadeUp {
        has_no_overview: true,
        ..MadeUp::default()
    });
    let without_a_total = Server::with(&[]).await;
    let servers = [
        Server::with(&[(LIMIT, "5")]).await,
        without_a_total.with_supplier(Arc::<MadeUp>::clone(&supplier)),
        server("0", &supplier).await,
        server("many", &supplier).await,
        server("5", &without_overview).await,
    ];
    for server in servers {
        assert!(!is_available(&server).await);
        for _ in 0..7 {
            let answer = server.post("/keyword-difficulty", tracking()).await;
            assert_eq!(answer.status, StatusCode::SERVICE_UNAVAILABLE);
            assert_eq!(answer.body["message"], NOT_SET_UP);
        }
    }
    let with_both = server("5", &supplier).await;
    assert!(is_available(&with_both).await);
    assert_eq!(supplier.asked(), [], "nobody pays to find out");
}

#[tokio::test]
async fn a_supplier_without_an_answer_counts_and_only_the_log_says_why() {
    let supplier = Arc::new(MadeUp::default());
    let server = server("2", &supplier).await;
    let lost = CallError::halt("account_refused", "Data supplier returned HTTP 401.");
    *supplier.refusal.lock().expect("a refusal") = Some(lost.person("Another sentence."));
    for network in [HERE, THERE] {
        let answer = server
            .ask((network, None), "/keyword-difficulty", Some(tracking()))
            .await;
        assert_eq!(answer.status, StatusCode::UNPROCESSABLE_ENTITY);
        let sentence = "The keyword data supplier could not answer. Try again later.";
        assert_eq!(answer.body["message"], sentence);
        assert_eq!(answer.body["statusCode"], 422);
    }
    assert_eq!(supplier.asked().len(), 2);
    let full = server.post("/keyword-difficulty", tracking()).await;
    assert_eq!(full.status, StatusCode::TOO_MANY_REQUESTS);
    let sentence = "This tool reached its daily limit on this installation. Try again tomorrow.";
    assert_eq!(full.body["message"], sentence);
    assert_eq!(supplier.asked(), []);
    server.host.clock().advance(Duration::DAY);
    let next = server.post("/keyword-difficulty", tracking()).await;
    assert_eq!(next.status, StatusCode::UNPROCESSABLE_ENTITY);
}

#[tokio::test]
async fn a_caller_looks_up_five_times_an_hour() {
    let supplier = Arc::new(MadeUp::default());
    let server = server("100", &supplier).await;
    for _ in 0..5 {
        let answer = server.post("/keyword-difficulty", tracking()).await;
        assert_eq!(answer.status, StatusCode::OK);
    }
    let refused = server.post("/keyword-difficulty", tracking()).await;
    assert_eq!(refused.status, StatusCode::TOO_MANY_REQUESTS);
    let sentence = "You have run 5 of these checks in an hour.";
    assert_eq!(refused.body["message"], sentence);
    assert_eq!(supplier.asked().len(), 5);
}

#[tokio::test]
async fn the_total_of_the_lookups_is_not_the_one_of_the_writing() {
    let supplier = Arc::new(MadeUp::default());
    let model = [
        (
            "PINLER_PUBLIC_TOOLS_MODEL_URL",
            "https://models.example/v1/",
        ),
        ("PINLER_PUBLIC_TOOLS_MODEL", "writer"),
        ("PINLER_PUBLIC_TOOLS_MODEL_DAILY_LIMIT", "0"),
        (LIMIT, "1"),
    ];
    let server = Server::with(&model).await;
    let server = server.with_supplier(Arc::<MadeUp>::clone(&supplier));
    let writing = json!({ "keyword": "time tracking" });
    let writing = server.post("/title-ideas", writing).await;
    assert_eq!(writing.status, StatusCode::TOO_MANY_REQUESTS);
    let found = server.post("/keyword-difficulty", tracking()).await;
    assert_eq!(found.status, StatusCode::OK);
}

#[tokio::test]
async fn a_keyword_a_market_and_a_language_have_their_rules() {
    let supplier = Arc::new(MadeUp::default());
    let server = server("100", &supplier).await;
    let long = |count: usize| "é".repeat(count);
    let mut network = 0;
    let mut ask = async |body| {
        network += 1;
        let network = format!("192.0.2.{network}");
        let answer = server.ask((&network, None), "/keyword-difficulty", Some(body));
        answer.await.status
    };
    for fitting in [
        json!({ "keywords": vec![long(80); 10] }),
        json!({ "keywords": [" ", "a"] }),
    ] {
        assert_eq!(ask(fitting).await, StatusCode::OK);
    }
    supplier.asked();
    for wrong in [
        json!({}),
        json!({ "keywords": [] }),
        json!({ "keywords": [" ", "\t"] }),
        json!({ "keywords": [""] }),
        json!({ "keywords": [long(81)] }),
        json!({ "keywords": vec!["a"; 11] }),
        json!({ "keywords": ["a"], "market": "gb" }),
        json!({ "keywords": ["a"], "market": "GBR" }),
        json!({ "keywords": ["a"], "language": "EN" }),
        json!({ "keywords": ["a"], "more": 1 }),
    ] {
        assert_eq!(ask(wrong).await, StatusCode::BAD_REQUEST);
    }
    assert_eq!(supplier.asked(), []);
}
