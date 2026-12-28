// SPDX-License-Identifier: Apache-2.0
//! Structured data for an article, an FAQ or a question with its answers.

use axum::Json;
use ever_pinler_core::problem::{FieldProblem, Problem};
use ever_pinler_http::{ApiResult, Body};
use ever_pinler_structured_data::{Refused, StructuredData, structured_data};
use serde::Deserialize;
use serde_json::{Map, Value};
use utoipa::openapi::RefOr;
use utoipa::openapi::schema::{
    AdditionalProperties, AnyOfBuilder, Object, ObjectBuilder, Ref, Schema, Type,
};
use utoipa::{PartialSchema, ToSchema};

use super::Asked;
use super::answers::AtLimit;

pub(super) const TOO_LONG: &str = "Some fields are too long. An FAQ takes up to 100 pairs, with questions up to 400 characters and answers up to 5,000. A Q&A takes a question name up to 400 characters, question text up to 5,000, and up to 50 answers of up to 10,000 characters each.";

/// The kinds of structured data.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, ToSchema)]
#[serde(rename_all = "lowercase")]
#[schema(as = StructuredDataKind)]
pub(crate) enum Kind {
    Article,
    Faq,
    Qa,
}

impl Kind {
    const fn name(self) -> &'static str {
        match self {
            Self::Article => "article",
            Self::Faq => "faq",
            Self::Qa => "qa",
        }
    }
}

/// A kind of structured data and the fields of its form.
#[derive(ToSchema)]
#[schema(as = StructuredDataInput)]
#[serde(deny_unknown_fields)]
#[expect(
    dead_code,
    reason = "the document shows it; the body is read as `OpenInput`"
)]
pub(crate) struct StructuredDataInput {
    #[schema(inline)]
    kind: Kind,
    fields: FieldsView,
}

/// The body as it is read: a field may hold anything, and the answer lists what is wrong with it.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct OpenInput {
    #[schema(inline)]
    kind: Kind,
    #[schema(value_type = Object)]
    fields: Map<String, Value>,
}

/// The JSON-LD, whose members the kind decides.
fn free_object() -> Object {
    let object = ObjectBuilder::new().schema_type(Type::Object);
    let any = AdditionalProperties::FreeForm(true);
    object.additional_properties(Some(any)).build()
}

/// The fields of each kind.
pub(crate) struct FieldsView;

impl PartialSchema for FieldsView {
    fn schema() -> RefOr<Schema> {
        let of = |name: String| Ref::from_schema_name(name);
        let forms = AnyOfBuilder::new()
            .item(of(ArticleFields::name().into_owned()))
            .item(of(FaqFields::name().into_owned()))
            .item(of(QaFields::name().into_owned()))
            .description(Some(
                "The fields of the kind, with the sizes the tool of an agent keeps to. A field that is missing or wrong is \
                 listed in the answer. The operation itself takes an article of any size.",
            ));
        let mut forms = forms.build();
        forms.schema_type = Type::Object.into();
        RefOr::T(Schema::AnyOf(forms))
    }
}

impl ToSchema for FieldsView {
    fn name() -> std::borrow::Cow<'static, str> {
        "StructuredDataFields".into()
    }

    fn schemas(schemas: &mut Vec<(String, RefOr<Schema>)>) {
        schemas.push((ArticleFields::name().into_owned(), ArticleFields::schema()));
        ArticleFields::schemas(schemas);
        schemas.push((FaqFields::name().into_owned(), FaqFields::schema()));
        FaqFields::schemas(schemas);
        schemas.push((QaFields::name().into_owned(), QaFields::schema()));
        QaFields::schemas(schemas);
    }
}

/// The three types of an article.
#[derive(ToSchema)]
#[expect(dead_code, reason = "only the document shows it")]
enum ArticleType {
    Article,
    BlogPosting,
    NewsArticle,
}

/// Whether an author is a person.
#[derive(ToSchema)]
#[expect(dead_code, reason = "only the document shows it")]
enum AuthorType {
    Person,
    Organization,
}

/// An article.
#[derive(ToSchema)]
#[schema(as = ArticleFields, rename_all = "camelCase")]
#[serde(deny_unknown_fields)]
#[expect(dead_code, reason = "only the document shows it")]
struct ArticleFields {
    #[schema(inline, nullable = false)]
    r#type: Option<ArticleType>,
    #[schema(nullable = false, max_length = 400)]
    headline: Option<String>,
    #[schema(nullable = false, max_length = 2000)]
    description: Option<String>,
    #[schema(nullable = false, max_length = 2048)]
    url: Option<String>,
    #[schema(nullable = false, max_items = 20, inline)]
    image_urls: Option<Vec<Address>>,
    #[schema(nullable = false, max_length = 40)]
    date_published: Option<String>,
    #[schema(nullable = false, max_length = 40)]
    date_modified: Option<String>,
    #[schema(nullable = false, max_items = 20)]
    authors: Option<Vec<ArticleAuthor>>,
    #[schema(nullable = false, max_length = 200)]
    publisher_name: Option<String>,
    #[schema(nullable = false, max_length = 2048)]
    publisher_logo_url: Option<String>,
}

/// An address.
#[derive(ToSchema)]
#[schema(max_length = 2048)]
#[expect(dead_code, reason = "only the document shows it")]
struct Address(String);

/// An author of an article.
#[derive(ToSchema)]
#[expect(dead_code, reason = "only the document shows it")]
struct ArticleAuthor {
    #[schema(nullable = false, max_length = 200)]
    name: Option<String>,
    #[schema(nullable = false, max_length = 2048)]
    url: Option<String>,
    #[schema(inline, nullable = false)]
    r#type: Option<AuthorType>,
}

/// Questions with one answer each.
#[derive(ToSchema)]
#[schema(as = FaqFields)]
#[serde(deny_unknown_fields)]
#[expect(dead_code, reason = "only the document shows it")]
struct FaqFields {
    #[schema(max_items = 100)]
    items: Vec<FaqPair>,
}

/// A question and its answer.
#[derive(ToSchema)]
#[expect(dead_code, reason = "only the document shows it")]
struct FaqPair {
    #[schema(max_length = 400)]
    question: String,
    #[schema(max_length = 5000)]
    answer: String,
}

/// One question with the answers people gave.
#[derive(ToSchema)]
#[schema(as = QaFields)]
#[serde(deny_unknown_fields)]
#[expect(dead_code, reason = "only the document shows it")]
struct QaFields {
    question: QaQuestion,
    #[schema(max_items = 50)]
    answers: Vec<QaAnswer>,
}

/// The question.
#[derive(ToSchema)]
#[schema(rename_all = "camelCase")]
#[expect(dead_code, reason = "only the document shows it")]
struct QaQuestion {
    #[schema(nullable = false, max_length = 400)]
    name: Option<String>,
    #[schema(nullable = false, max_length = 5000)]
    text: Option<String>,
    #[schema(nullable = false, minimum = 0)]
    answer_count: Option<i64>,
    #[schema(nullable = false, max_length = 40)]
    date_published: Option<String>,
    #[schema(nullable = false)]
    author: Option<QaPerson>,
}

/// An answer.
#[derive(ToSchema)]
#[schema(rename_all = "camelCase")]
#[expect(dead_code, reason = "only the document shows it")]
struct QaAnswer {
    #[schema(nullable = false, max_length = 10_000)]
    text: Option<String>,
    #[schema(nullable = false)]
    upvote_count: Option<i64>,
    #[schema(nullable = false, max_length = 40)]
    date_published: Option<String>,
    #[schema(nullable = false, max_length = 2048)]
    url: Option<String>,
    #[schema(nullable = false)]
    author: Option<QaPerson>,
    #[schema(nullable = false)]
    accepted: Option<bool>,
}

/// Who asked or answered.
#[derive(ToSchema)]
#[expect(dead_code, reason = "only the document shows it")]
struct QaPerson {
    #[schema(nullable = false, max_length = 200)]
    name: Option<String>,
    #[schema(nullable = false, max_length = 2048)]
    url: Option<String>,
}

/// Structured data, ready to paste, and what is wrong with its fields.
#[derive(ToSchema)]
#[schema(as = StructuredData)]
#[expect(
    dead_code,
    reason = "the document shows it; the answer is what the library made"
)]
pub(crate) struct StructuredDataView {
    #[schema(schema_with = free_object)]
    json: Value,
    /// The JSON-LD, indented.
    text: String,
    /// The JSON-LD inside a script tag, ready to paste into the page head.
    script: String,
    issues: Vec<FieldIssue>,
}

/// What is wrong with a field.
#[derive(ToSchema)]
#[schema(as = StructuredDataIssue)]
#[expect(
    dead_code,
    reason = "the document shows it; the answer is what the library made"
)]
pub(crate) struct FieldIssue {
    field: String,
    #[schema(inline)]
    severity: Severity,
    message: String,
}

/// How bad it is.
#[derive(ToSchema)]
#[schema(rename_all = "lowercase")]
#[expect(dead_code, reason = "only the document shows it")]
enum Severity {
    Error,
    Warning,
}

/// Build Article, FAQPage or QAPage JSON-LD and list missing or invalid fields
#[utoipa::path(
    post,
    path = "/v1/public-tools/structured-data",
    operation_id = "buildStructuredData",
    tag = "Free tools",
    request_body = StructuredDataInput,
    responses(
        (
            status = 200,
            description = "JSON-LD, its script tag and the field issues.",
            body = StructuredDataView
        ),
        AtLimit
    )
)]
pub(crate) async fn build_structured_data(
    asked: Asked,
    Body(input): Body<OpenInput>,
) -> ApiResult<Json<StructuredData>> {
    let OpenInput { kind, fields } = input;
    let fields = Value::Object(fields);
    if !fits(kind, &fields) {
        return Err(too_long().into());
    }
    let made = asked
        .work(move || structured_data(kind.name(), &fields))
        .await?;
    let made = made.map_err(|refused: Refused| Problem::bad_request(refused.to_string()))?;
    Ok(Json(made))
}

fn too_long() -> Problem {
    let problem = FieldProblem {
        path: "fields".to_owned(),
        message: TOO_LONG.to_owned(),
    };
    Problem::invalid(TOO_LONG, vec![problem])
}

/// Whether an FAQ or a question with answers keeps to its sizes. Lengths are counted in the units of UTF-16. A value of
/// another type fits, since the answer lists it as a problem of its field.
fn fits(kind: Kind, fields: &Value) -> bool {
    match kind {
        Kind::Article => true,
        Kind::Faq => {
            let items = entries(&fields["items"]);
            let pair_fits = |item: &Value| {
                is_within(&item["question"], 400) && is_within(&item["answer"], 5000)
            };
            items.len() <= 100 && items.iter().all(pair_fits)
        }
        Kind::Qa => {
            let question = &fields["question"];
            let answers = entries(&fields["answers"]);
            is_within(&question["name"], 400)
                && is_within(&question["text"], 5000)
                && answers.len() <= 50
                && answers
                    .iter()
                    .all(|answer| is_within(&answer["text"], 10_000))
        }
    }
}

fn entries(list: &Value) -> &[Value] {
    list.as_array().map_or(&[], Vec::as_slice)
}

fn is_within(text: &Value, most: usize) -> bool {
    let text = text.as_str().unwrap_or_default();
    text.len() <= most || text.encode_utf16().count() <= most
}
