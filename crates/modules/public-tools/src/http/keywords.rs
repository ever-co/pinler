// SPDX-License-Identifier: Apache-2.0
//! Figures for keywords from the keyword supplier of the operator.

use axum::Json;
use ever_pinler_core::problem::Problem;
use ever_pinler_http::{ApiResult, Body};
use ever_pinler_research_provider_api::{KeywordFigures, KeywordOverviewRequest};
use ever_pinler_text_rules::characters::trim;
use serde::{Deserialize, Serialize};
use serde_json::Number;
use utoipa::ToSchema;

use super::answers::AtLimit;
use super::{Asked, no_answer};
use crate::daily::Spent;
use crate::limits::Class;
use crate::{keyword_supplier, settings};

const NOT_SET_UP: &str = "Keyword data is not set up on this installation.";
const NO_ANSWER: &str = "The keyword data supplier could not answer. Try again later.";
const ONLY_BLANKS: &str = "Send at least one keyword.";

/// The keywords and where they are searched.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
#[schema(as = KeywordDifficultyInput)]
pub(crate) struct KeywordDifficultyInput {
    #[schema(value_type = Vec<SearchedKeyword>, inline, min_items = 1, max_items = 10)]
    keywords: Vec<String>,
    /// A country in two capital letters.
    #[serde(default = "united_states")]
    #[schema(pattern = "^[A-Z]{2}$", default = "US")]
    market: String,
    /// A language in two small letters.
    #[serde(default = "english")]
    #[schema(pattern = "^[a-z]{2}$", default = "en")]
    language: String,
}

fn united_states() -> String {
    "US".to_owned()
}

fn english() -> String {
    "en".to_owned()
}

/// A keyword.
#[derive(ToSchema)]
#[schema(min_length = 1, max_length = 80)]
#[expect(dead_code, reason = "the document shows it; it is read as a text")]
struct SearchedKeyword(String);

/// The figures of each keyword.
#[derive(Debug, Serialize, ToSchema)]
#[schema(as = KeywordDifficulty)]
pub(crate) struct KeywordDifficulty {
    market: String,
    language: String,
    keywords: Vec<Figures>,
}

/// The figures of one keyword. A value the supplier did not return is null.
#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
#[schema(as = KeywordDifficultyFigures)]
pub(crate) struct Figures {
    keyword: String,
    /// How hard it is to rank for.
    #[schema(value_type = Option<f64>, required = true, minimum = 0, maximum = 100)]
    difficulty: Option<Number>,
    #[schema(value_type = Option<u64>, required = true)]
    search_volume: Option<Number>,
    #[schema(value_type = Option<f64>, required = true)]
    competition: Option<Number>,
    #[schema(required = true)]
    competition_level: Option<String>,
    /// What a click costs advertisers.
    #[schema(value_type = Option<f64>, required = true)]
    cpc: Option<Number>,
}

impl From<KeywordFigures> for Figures {
    fn from(found: KeywordFigures) -> Self {
        Self {
            keyword: found.keyword,
            difficulty: found.difficulty,
            search_volume: found.search_volume,
            competition: found.competition,
            competition_level: found.competition_level,
            cpc: found.cpc,
        }
    }
}

/// Every keyword once, in small letters.
fn each_once(keywords: &[String]) -> Vec<String> {
    let mut each = Vec::new();
    for keyword in keywords {
        let keyword = trim(keyword).to_lowercase();
        if !keyword.is_empty() && !each.contains(&keyword) {
            each.push(keyword);
        }
    }
    each
}

/// Read difficulty, search volume and competition for up to 10 keywords with the operator's keyword data account
///
/// Unavailable (503) until the operator sets the account of a keyword data supplier and
/// PINLER_PUBLIC_TOOLS_KEYWORD_DAILY_LIMIT.
#[utoipa::path(
    post,
    path = "/v1/public-tools/keyword-difficulty",
    operation_id = "checkKeywordDifficulty",
    tag = "Free tools",
    request_body = KeywordDifficultyInput,
    responses(
        (
            status = 200,
            description = "Keyword metrics. A value the supplier did not return is null.",
            body = KeywordDifficulty
        ),
        AtLimit
    )
)]
pub(crate) async fn check_keyword_difficulty(
    asked: Asked,
    Body(input): Body<KeywordDifficultyInput>,
) -> ApiResult<Json<KeywordDifficulty>> {
    let KeywordDifficultyInput {
        keywords,
        market,
        language,
    } = input;
    let keywords = each_once(&keywords);
    if keywords.is_empty() {
        return Err(Problem::bad_request(ONLY_BLANKS).into());
    }
    let cx = asked.on()?;
    let supplier = keyword_supplier::of_the_operator(cx).await?;
    let supplier = supplier.ok_or_else(|| Problem::unavailable("not_configured", NOT_SET_UP))?;

    let call = cx.installation_call();
    let request = KeywordOverviewRequest {
        keywords,
        market: market.clone(),
        language: language.clone(),
    };
    let look_up = async move { supplier.overview(&call, request).await };
    let most = settings::lookups_a_day(cx.env());
    let paid = (Class::Keywords, Spent::Keywords, most);
    let found = asked.pay_for(paid, look_up).await?;
    let found = found.map_err(|error| no_answer(NO_ANSWER, error))?;
    let keywords = found.keywords.into_iter();
    Ok(Json(KeywordDifficulty {
        market,
        language,
        keywords: keywords.map(Figures::from).collect(),
    }))
}
