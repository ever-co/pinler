// SPDX-License-Identifier: Apache-2.0
//! The answers of a project in two windows of days, compared.

use axum::Json;
use axum::extract::{RawQuery, State};
use ever_pinler_auth::SignedIn;
use ever_pinler_core::problem::Problem;
use ever_pinler_http::{ApiResult, Paging, Path};
use ever_pinler_module_api::ModuleContext;
use serde_json::{Map, Value, json};
use time::Date;
use time::macros::format_description;
use url::form_urlencoded;
use utoipa::IntoParams;
use utoipa::openapi::Required;
use utoipa::openapi::path::{Parameter, ParameterBuilder, ParameterIn};
use utoipa::openapi::schema::{KnownFormat, ObjectBuilder, SchemaFormat, Type};
use uuid::Uuid;

use super::{Opened, open};
use crate::figures::cohorts::{self, CohortsView, Compared, Days, Page};
use crate::figures::{self, Of};

const NO_DAY: &str = "Use a valid UTC calendar date in YYYY-MM-DD format.";
const OTHER_LENGTH: &str = "Each window must cover between 1 and 365 UTC calendar days.";
const NOT_IN_ORDER: &str = "The baseline window must end before the current window starts.";
const TOO_MUCH_EVIDENCE: &str = "Select at most 20 evidence samples per page.";
/// The most groups of a page, and how many a reader gets who names no number.
const MOST_GROUPS: u32 = 200;
const USUAL_GROUPS: u32 = 50;
/// The most answers a page of evidence shows.
const MOST_EVIDENCE: u32 = 20;
/// The answers a page of evidence shows when a reader names no number.
const USUAL_EVIDENCE: u32 = 5;
/// The largest number of answers a reader can skip.
const LAST_OFFSET: u32 = 2_147_483_647;

/// The two windows and the pages as they were sent, by name. Each is read here, so a mistake gets the sentence of this
/// route.
pub(crate) struct CohortsQuery(Map<String, Value>);

impl CohortsQuery {
    /// A name that stands there twice is a list, and no day or number.
    fn of(query: Option<&str>) -> Self {
        let mut sent: Map<String, Value> = Map::new();
        for (name, text) in form_urlencoded::parse(query.unwrap_or_default().as_bytes()) {
            let text = Value::String(text.into_owned());
            match sent.get_mut(name.as_ref()) {
                None => {
                    sent.insert(name.into_owned(), text);
                }
                Some(first) => *first = Value::Array(vec![first.take(), text]),
            }
        }
        Self(sent)
    }

    fn compared(&self) -> Result<Compared, Problem> {
        let sent = |name: &str| self.0.get(name);
        Ok(Compared {
            windows: [
                days(sent("baselineFrom"), sent("baselineTo"))?,
                days(sent("currentFrom"), sent("currentTo"))?,
            ],
            groups: page::<USUAL_GROUPS>(sent("limit"), sent("offset"))?,
            evidence: page::<USUAL_EVIDENCE>(sent("evidenceLimit"), sent("evidenceOffset"))?,
        })
    }
}

impl IntoParams for CohortsQuery {
    fn into_params(_: impl Fn() -> Option<ParameterIn>) -> Vec<Parameter> {
        let parameter = |name: &str, says: &str| {
            let parameter = ParameterBuilder::new().name(name);
            parameter
                .parameter_in(ParameterIn::Query)
                .description(Some(says))
        };
        let day = |name: &str, says: &str, example: &str| {
            let day = ObjectBuilder::new().schema_type(Type::String);
            let day = day.format(Some(SchemaFormat::KnownFormat(KnownFormat::Date)));
            let parameter = parameter(name, says).required(Required::True);
            parameter
                .schema(Some(day))
                .example(Some(json!(example)))
                .build()
        };
        let number = |name: &str, says: &str, [least, most, usual]: [u32; 3]| {
            let number = ObjectBuilder::new().schema_type(Type::Integer);
            let number = number.minimum(Some(least)).maximum(Some(most));
            let number = number.default(Some(usual.into()));
            let parameter = parameter(name, says).required(Required::False);
            parameter.schema(Some(number)).build()
        };
        let from = "The first day of the baseline window, in UTC.";
        let to = "The last day of the baseline window. It counts.";
        let later_from = "The first day of the current window.";
        let later_to = "The last day of the current window. It counts.";
        let groups = "How many groups to return";
        let samples = "Evidence samples per summary and per group window.";
        let skipped = "Samples to skip separately in each evidence list.";
        vec![
            day("baselineFrom", from, "2026-09-01"),
            day("baselineTo", to, "2026-09-30"),
            day("currentFrom", later_from, "2026-10-01"),
            day("currentTo", later_to, "2026-10-31"),
            number("limit", groups, [1, MOST_GROUPS, USUAL_GROUPS]),
            number("offset", "How many groups to skip", [0, LAST_OFFSET, 0]),
            number("evidenceLimit", samples, [1, MOST_EVIDENCE, USUAL_EVIDENCE]),
            number("evidenceOffset", skipped, [0, LAST_OFFSET, 0]),
        ]
    }
}

fn days(from: Option<&Value>, to: Option<&Value>) -> Result<Days, Problem> {
    let read = |sent: Option<&Value>| {
        let day = sent.and_then(Value::as_str).and_then(day);
        day.ok_or_else(|| Problem::bad_request(NO_DAY))
    };
    let (from, to) = (read(from)?, read(to)?);
    let span = (to - from).whole_days();
    if (0..365).contains(&span) {
        return Ok(Days { from, to });
    }
    Err(Problem::bad_request(OTHER_LENGTH))
}

/// A day from the year 1 on, written with four, two and two digits.
fn day(written: &str) -> Option<Date> {
    let is_plain = written.starts_with(|first: char| first.is_ascii_digit());
    let form = format_description!("[year]-[month]-[day]");
    let day = Date::parse(written, form).ok().filter(|_| is_plain)?;
    (day.year() > 0).then_some(day)
}

/// A page by the rules every list has.
fn page<const USUAL: u32>(limit: Option<&Value>, offset: Option<&Value>) -> Result<Page, Problem> {
    let sent = json!({ "limit": limit, "offset": offset });
    let page: Paging<USUAL> =
        serde_json::from_value(sent).map_err(|why| Problem::bad_request(why.to_string()))?;
    Ok(Page {
        limit: page.limit(),
        offset: page.offset(),
    })
}

/// What the project itself decides: whose it is comes before whether the windows follow each other.
fn check(asked: &Compared) -> Result<(), Problem> {
    let [baseline, current] = asked.windows;
    if baseline.to >= current.from {
        return Err(Problem::bad_request(NOT_IN_ORDER));
    }
    if asked.evidence.limit > MOST_EVIDENCE.into() {
        return Err(Problem::bad_request(TOO_MUCH_EVIDENCE));
    }
    Ok(())
}

/// Compare observed answer cohorts across two UTC date windows
///
/// Select inclusive calendar dates, up to 365 days per window. The baseline must precede the current window. Samples use
/// their recorded capture time when supplied, otherwise the run creation date. Identical imports within a series count
/// once across project history. Live responses count separately. Group totals use exact observed selectors and the run
/// series. A percentage-point change requires both periods, known matching selectors and a known denominator for that
/// metric in each period. Results describe measured differences. Each evidence run can be opened through the project's
/// run endpoint.
#[utoipa::path(
    get,
    path = "/v1/projects/{id}/answer-cohorts",
    operation_id = "compareAnswerCohorts",
    tag = "Reports",
    params(("id" = Uuid, Path, description = "The project."), CohortsQuery),
    responses((status = 200, description = "Both complete window totals and a page of matched or one-sided groups.", body = CohortsView))
)]
pub(crate) async fn compare_answer_cohorts(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    RawQuery(raw): RawQuery,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<CohortsView>> {
    let asked = CohortsQuery::of(raw.as_deref()).compared()?;
    let Opened { txn, project } = open(&cx, &caller, id).await?;
    if let Err(refusal) = check(&asked) {
        txn.rollback().await?;
        return Err(refusal.into());
    }
    let of = Of {
        project: id,
        domain: &project.domain,
    };
    figures::catch_up(&cx, &txn, of).await?;
    let view = cohorts::compare(&txn, id, asked).await?;
    txn.commit().await?;
    Ok(Json(view))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::figures::tests::cases_of;

    /// The windows the old app took and refused, each with its sentence.
    #[test]
    fn a_window_is_read_as_the_old_app_read_it() {
        let cases = cases_of("date-window");
        assert!(cases.len() > 30);
        for case in cases {
            let sent = |place: usize| case["input"].get(place);
            let found = days(sent(0), sent(1));
            let name = &case["name"];
            if let Some(refusal) = case["error"].as_str() {
                assert_eq!(found.unwrap_err().message, refusal, "{name}");
                continue;
            }
            let found = found.unwrap_or_else(|_| panic!("{name} is refused"));
            assert_eq!(found.from.to_string(), case["output"]["from"], "{name}");
            assert_eq!(found.to.to_string(), case["output"]["to"], "{name}");
        }
    }
}
