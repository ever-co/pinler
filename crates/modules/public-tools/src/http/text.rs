// SPDX-License-Identifier: Apache-2.0
//! How easy a text is to read.

use axum::Json;
use ever_pinler_http::{ApiResult, Body};
use ever_pinler_readability::{Report, analyze};
use serde::Deserialize;
use utoipa::ToSchema;

use super::Asked;
use super::answers::AtLimit;

/// The text to measure: plain text, Markdown or HTML.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
#[schema(as = ReadabilityInput)]
pub(crate) struct ReadabilityInput {
    #[schema(min_length = 1, max_length = 100_000)]
    text: String,
}

/// How easy a text is to read. A text without words has zeros, no band and no tips.
#[derive(ToSchema)]
#[schema(as = Readability, rename_all = "camelCase")]
#[expect(
    dead_code,
    reason = "the document shows it; the answer is the report of the library"
)]
pub(crate) struct ReadabilityView {
    words: u32,
    sentences: u32,
    syllables: u32,
    /// Letters and digits inside words.
    characters: u32,
    paragraphs: u32,
    flesch_kincaid_grade: f64,
    flesch_reading_ease: f64,
    average_sentence_length: f64,
    average_syllables_per_word: f64,
    /// The first ten sentences with more than 25 words.
    long_sentences: Vec<LongSentenceView>,
    long_sentence_count: u32,
    complex_words: u32,
    passive_hints: u32,
    reading_minutes: u32,
    #[schema(required = true)]
    band: Option<BandView>,
    tips: Vec<String>,
}

/// A sentence to split.
#[derive(ToSchema)]
#[schema(as = LongSentence)]
#[expect(
    dead_code,
    reason = "the document shows it; the answer is the report of the library"
)]
pub(crate) struct LongSentenceView {
    text: String,
    words: u32,
}

/// The reading ease in words.
#[derive(ToSchema)]
#[schema(as = ReadabilityBand)]
#[expect(
    dead_code,
    reason = "the document shows it; the answer is the report of the library"
)]
pub(crate) enum BandView {
    #[schema(rename = "very easy")]
    VeryEasy,
    #[schema(rename = "easy")]
    Easy,
    #[schema(rename = "fairly easy")]
    FairlyEasy,
    #[schema(rename = "plain")]
    Plain,
    #[schema(rename = "fairly hard")]
    FairlyHard,
    #[schema(rename = "hard")]
    Hard,
    #[schema(rename = "very hard")]
    VeryHard,
}

/// Score English text with the Flesch-Kincaid grade and reading ease, with tips
#[utoipa::path(
    post,
    path = "/v1/public-tools/readability",
    operation_id = "analyzeReadability",
    tag = "Free tools",
    request_body = ReadabilityInput,
    responses(
        (status = 200, description = "Readability scores and tips.", body = ReadabilityView),
        AtLimit
    )
)]
pub(crate) async fn analyze_readability(
    asked: Asked,
    Body(input): Body<ReadabilityInput>,
) -> ApiResult<Json<Report>> {
    let report = asked.work(move || analyze(&input.text)).await?;
    Ok(Json(report))
}
