// SPDX-License-Identifier: Apache-2.0
//! Titles and descriptions the operator's model suggests.

use axum::Json;
use ever_pinler_core::problem::Problem;
use ever_pinler_http::{ApiResult, Body};
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

use super::answers::AtLimit;
use super::{Asked, no_answer};
use crate::daily::Spent;
use crate::ideas::{self, Idea, Range};
use crate::limits::Class;
use crate::model::Model;
use crate::settings;

const NOT_SET_UP: &str = "Writing suggestions are not set up on this installation.";
const NO_ANSWER: &str = "The writing model could not answer. Try again later.";
const TITLES: usize = 8;
const TITLE: Range = Range { min: 30, max: 60 };
const DESCRIPTIONS: usize = 5;
const DESCRIPTION: Range = Range { min: 120, max: 155 };

/// What the titles are for.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
#[schema(as = TitleIdeasInput)]
pub(crate) struct TitleIdeasInput {
    #[schema(min_length = 1, max_length = 80, extensions(("x-trim" = json!(true))))]
    keyword: String,
    #[serde(default)]
    tone: Tone,
    #[schema(nullable = false, max_length = 80, extensions(("x-trim" = json!(true))))]
    audience: Option<String>,
}

/// The style of a title.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "kebab-case")]
#[schema(as = TitleTone, default = "informative")]
pub(crate) enum Tone {
    #[default]
    Informative,
    Question,
    HowTo,
    List,
    Commercial,
    Comparison,
}

impl Tone {
    /// What the model reads about the style.
    const fn brief(self) -> &'static str {
        match self {
            Self::Informative => "Plain and descriptive.",
            Self::Question => "Phrased as the question a searcher asks.",
            Self::HowTo => r#"Starts with "How to" or describes the steps."#,
            Self::List => "A numbered list title, with a realistic count.",
            Self::Commercial => {
                "For someone ready to choose or buy. Mentions the benefit, never a price or discount that was not given."
            }
            Self::Comparison => {
                r#"Compares options, for example "X vs Y" or "best X for Y", without naming brands that were not given."#
            }
        }
    }
}

/// The page the descriptions are for.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
#[schema(as = MetaDescriptionsInput)]
pub(crate) struct MetaDescriptionsInput {
    #[schema(min_length = 1, max_length = 120, extensions(("x-trim" = json!(true))))]
    title: String,
    #[schema(nullable = false, max_length = 160, extensions(("x-trim" = json!(true))))]
    keywords: Option<String>,
    #[schema(nullable = false, max_length = 1000, extensions(("x-trim" = json!(true))))]
    summary: Option<String>,
}

/// Titles a model wrote. It can give fewer than it is asked for.
#[derive(Debug, Serialize, ToSchema)]
#[schema(as = TitleIdeas)]
pub(crate) struct TitleIdeas {
    keyword: String,
    #[schema(inline)]
    tone: Tone,
    /// The recommended length in characters.
    range: Range,
    ideas: Vec<Idea>,
}

/// Descriptions a model wrote. It can give fewer than it is asked for.
#[derive(Debug, Serialize, ToSchema)]
#[schema(as = DescriptionIdeas)]
pub(crate) struct DescriptionIdeas {
    title: String,
    /// The recommended length in characters.
    range: Range,
    ideas: Vec<Idea>,
}

/// The model of the operator, for the routes that need one.
fn set_up(asked: &Asked) -> ApiResult<Model> {
    let model = Model::of(asked.on()?.env());
    model.ok_or_else(|| Problem::unavailable("not_configured", NOT_SET_UP).into())
}

/// Asks the model once. Both tools count as one, for a caller and for the day.
async fn write(asked: &Asked, model: Model, system: String, user: String) -> ApiResult<String> {
    let cx = asked.on()?.clone();
    let most = settings::writings_a_day(cx.env());
    let call = async move { model.ask(cx.outbound(), &system, &user).await };
    let paid = (Class::Model, Spent::Model, most);
    let said = asked.pay_for(paid, call).await?;
    said.map_err(|error| no_answer(NO_ANSWER, error))
}

/// Suggest title tags for a keyword with the operator's writing model
///
/// Unavailable (503) until the operator sets PINLER_PUBLIC_TOOLS_MODEL_URL and PINLER_PUBLIC_TOOLS_MODEL.
#[utoipa::path(
    post,
    path = "/v1/public-tools/title-ideas",
    operation_id = "suggestTitles",
    tag = "Free tools",
    request_body = TitleIdeasInput,
    responses(
        (status = 200, description = "Title ideas with their length.", body = TitleIdeas),
        AtLimit
    )
)]
pub(crate) async fn suggest_titles(
    asked: Asked,
    Body(input): Body<TitleIdeasInput>,
) -> ApiResult<Json<TitleIdeas>> {
    let model = set_up(&asked)?;
    let TitleIdeasInput {
        keyword,
        tone,
        audience,
    } = input;
    let system = [
        r#"You write HTML title tags for web pages. Return only JSON shaped like {"ideas": ["..."]} with 8 titles. Each title is"#,
        &format!("{} to {}", TITLE.min, TITLE.max),
        "characters, uses the keyword naturally, makes no promise the page may not keep, \
         and has no quotes, emojis or invented numbers, prices or years. Write in the language of the keyword. Style:",
        tone.brief(),
    ]
    .join(" ");
    let mut user = format!("Keyword: {keyword}");
    push(&mut user, "Audience: ", audience);
    let answer = write(&asked, model, system, user).await?;
    Ok(Json(TitleIdeas {
        keyword,
        tone,
        range: TITLE,
        ideas: ideas::read(&answer, TITLES, TITLE),
    }))
}

/// Suggest meta descriptions for a page with the operator's writing model
///
/// Unavailable (503) until the operator sets PINLER_PUBLIC_TOOLS_MODEL_URL and PINLER_PUBLIC_TOOLS_MODEL.
#[utoipa::path(
    post,
    path = "/v1/public-tools/meta-descriptions",
    operation_id = "suggestMetaDescriptions",
    tag = "Free tools",
    request_body = MetaDescriptionsInput,
    responses(
        (status = 200, description = "Description ideas with their length.", body = DescriptionIdeas),
        AtLimit
    )
)]
pub(crate) async fn suggest_meta_descriptions(
    asked: Asked,
    Body(input): Body<MetaDescriptionsInput>,
) -> ApiResult<Json<DescriptionIdeas>> {
    let model = set_up(&asked)?;
    let MetaDescriptionsInput {
        title,
        keywords,
        summary,
    } = input;
    let system = [
        r#"You write meta descriptions for web pages. Return only JSON shaped like {"ideas": ["..."]} with 5 descriptions. Each is"#,
        &format!("{} to {}", DESCRIPTION.min, DESCRIPTION.max),
        "characters, says what the page gives the reader, uses the main keyword once, \
         is in active voice, and has no quotes, emojis or claims the page details do not support. Write in the language of the title.",
    ]
    .join(" ");
    let mut user = format!("Page title: {title}");
    push(&mut user, "Keywords: ", keywords);
    push(&mut user, "What the page covers: ", summary);
    let answer = write(&asked, model, system, user).await?;
    Ok(Json(DescriptionIdeas {
        title,
        range: DESCRIPTION,
        ideas: ideas::read(&answer, DESCRIPTIONS, DESCRIPTION),
    }))
}

/// Adds a line about the page, when there is something to say.
fn push(user: &mut String, name: &str, value: Option<String>) {
    if let Some(value) = value.filter(|value| !value.is_empty()) {
        user.extend(["\n", name, &value]);
    }
}
