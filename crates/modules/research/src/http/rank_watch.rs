// SPDX-License-Identifier: Apache-2.0
//! Following the rank of a keyword a run found. The draft reads the keyword, its country and location as the run
//! recorded them, and the suppliers of the workspace that can measure a rank there; saving keeps the chosen supplier
//! and device as a check of the watchlist. The check's id is made of its source, so saving the same choice again keeps
//! one row. Running or scheduling it is a separate step.

use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use ever_pinler_auth::SignedIn;
use ever_pinler_core::principal::Principal;
use ever_pinler_core::problem::Problem;
use ever_pinler_core::scope::TenantScope;
use ever_pinler_http::{ApiResult, Body, Path};
use ever_pinler_module_api::{ModuleContext, PartView};
use ever_pinler_plugin_api::settings::{Choices, Field, FieldKind};
use ever_pinler_projects_api::Project;
use ever_pinler_research_provider_api::Observation;
use serde_json::{Map, Value, json};
use uuid::Uuid;

use super::{Opened, open};
use crate::named_id::named_id;
use crate::runs;
use crate::supplier::{Supplier, suppliers};
use crate::tables::run::{self, Status};
use crate::views::{
    RankSupplierView, RankWatchDraft, RankWatchRequest, WatchItemView, findings_of,
};
use crate::watches::{self, NewWatch};

const RUN_NOT_FOUND: &str = "Source run was not found.";
const RUN_NOT_COMPLETE: &str = "The source run must be complete.";
const OBSERVATION_NOT_FOUND: &str = "Source observation was not found.";
const NO_KEYWORD: &str = "This observation has no trackable keyword.";
const BAD_COUNTRY: &str = "The recorded country cannot be used for rank tracking.";
const OTHER_LANGUAGE: &str = "The recorded language differs from the project language.";
const BAD_LOCATION: &str = "The discovery location code is invalid.";
const NO_SUPPLIER: &str = "Select a configured rank provider that supports this location.";
const NO_DEVICE: &str = "Select an available device.";

/// The operation of a supplier that measures the rank of a keyword.
const RANK: &str = "rank";
/// The longest keyword, counted as the old app counted it.
const LONGEST_KEYWORD: usize = 700;
/// The largest whole number a browser keeps exactly.
const LARGEST_SAFE: i64 = (1 << 53) - 1;

/// Prepare a rank watch
///
/// Reads a keyword a completed run found, with the rank suppliers and devices available for its location.
#[utoipa::path(
    get,
    path = "/v1/projects/{id}/runs/{runId}/observations/{index}/rank-watch",
    operation_id = "prepareKeywordRankWatch",
    tag = "Plans",
    params(
        ("id" = Uuid, Path, description = "The project."),
        ("runId" = Uuid, Path, description = "The run."),
        ("index" = i64, Path, minimum = 0, description = "The place of the observation in the run.")
    ),
    responses((status = 200, description = "Compatible providers and selectable devices for this source.", body = RankWatchDraft))
)]
pub(crate) async fn prepare_rank_watch(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path((id, run_id, index)): Path<(Uuid, Uuid, i64)>,
) -> ApiResult<Json<RankWatchDraft>> {
    let draft = draft(&cx, &caller, id, run_id, index).await?;
    Ok(Json(draft))
}

/// Save a rank watch
///
/// Keeps the chosen supplier and device for a keyword a run found as a check of the watchlist. Running or scheduling a
/// check is a separate action.
#[utoipa::path(
    post,
    path = "/v1/projects/{id}/runs/{runId}/observations/{index}/rank-watch",
    operation_id = "saveKeywordRankWatch",
    tag = "Plans",
    params(
        ("id" = Uuid, Path, description = "The project."),
        ("runId" = Uuid, Path, description = "The run."),
        ("index" = i64, Path, minimum = 0, description = "The place of the observation in the run.")
    ),
    request_body = RankWatchRequest,
    responses((status = 201, description = "The saved check.", body = WatchItemView))
)]
pub(crate) async fn save_rank_watch(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path((id, run_id, index)): Path<(Uuid, Uuid, i64)>,
    Body(chosen): Body<RankWatchRequest>,
) -> ApiResult<(StatusCode, Json<WatchItemView>)> {
    let draft = draft(&cx, &caller, id, run_id, index).await?;
    let found = draft
        .providers
        .iter()
        .find(|one| one.id == chosen.provider_id);
    let supplier =
        found.ok_or_else(|| Problem::conflict("rank_provider_unavailable", NO_SUPPLIER))?;
    let device_fits = if supplier.devices.is_empty() {
        chosen.device.is_none()
    } else {
        chosen
            .device
            .as_ref()
            .is_some_and(|device| supplier.devices.contains(device))
    };
    if !device_fits {
        return Err(Problem::bad_request(NO_DEVICE).into());
    }
    let input = rank_input(&draft, supplier, chosen.device.as_deref());
    let source = json!([run_id, index, supplier.id, chosen.device]);
    let new = NewWatch {
        id: named_id(id, &format!("pinler/discovery/{source}")),
        project: id,
        name: draft.keyword.clone(),
        kind: "keyword".to_owned(),
        provider: supplier.id.clone(),
        capability: RANK.to_owned(),
        input,
        source: Some((run_id, i32::try_from(index).unwrap_or_default())),
        at: cx.now(),
    };
    let scope = TenantScope::of(&caller);
    let txn = cx.txn(&scope).await?;
    let saved = watches::keep(&txn, scope.workspace().0, new).await?;
    txn.commit().await?;
    Ok((StatusCode::CREATED, Json(saved.into())))
}

/// The input of the rank check: the keyword, the device, the country when the supplier takes one, and the location.
fn rank_input(
    draft: &RankWatchDraft,
    supplier: &RankSupplierView,
    device: Option<&str>,
) -> Map<String, Value> {
    let mut input = Map::new();
    input.insert("keyword".to_owned(), json!(draft.keyword));
    if let Some(device) = device {
        input.insert("device".to_owned(), json!(device));
    }
    if supplier.country_input {
        input.insert("country".to_owned(), json!(draft.market));
    }
    if let Some(location) = draft.location_code {
        input.insert("locationCode".to_owned(), json!(location));
    }
    input
}

/// What the run recorded about a keyword, checked in the order of the old app.
struct Source {
    keyword: String,
    market: String,
    location: Option<i64>,
}

/// The draft of a rank watch, with the suppliers of the workspace that can measure it.
async fn draft(
    cx: &ModuleContext,
    caller: &Principal,
    id: Uuid,
    run_id: Uuid,
    index: i64,
) -> ApiResult<RankWatchDraft> {
    let Opened { txn, project } = open(cx, caller, id).await?;
    let found = runs::find(&txn, id, run_id).await?;
    txn.rollback().await?;
    let row = found.ok_or_else(|| Problem::not_found(RUN_NOT_FOUND))?;
    let source = source_of(&row, &project, index)?;
    let scope = TenantScope::of(caller);
    let all = suppliers(cx, &scope).await?;
    let providers = all
        .iter()
        .filter_map(|supplier| rank_supplier(supplier, &source, &project, &row))
        .collect();
    Ok(RankWatchDraft {
        keyword: source.keyword,
        market: source.market,
        language: project.language,
        location_code: source.location,
        providers,
    })
}

fn source_of(row: &run::Model, project: &Project, index: i64) -> Result<Source, Problem> {
    if row.status != Status::Completed {
        return Err(Problem::conflict("source_run_incomplete", RUN_NOT_COMPLETE));
    }
    let (observations, _, _) = findings_of(row);
    let place = usize::try_from(index).ok();
    let observation = place.and_then(|place| observations.get(place));
    let observation = observation.ok_or_else(|| Problem::not_found(OBSERVATION_NOT_FOUND))?;
    let keyword = trackable(observation).ok_or_else(|| Problem::bad_request(NO_KEYWORD))?;
    let input = row.input.as_object();
    let details = observation.details.as_ref();
    let country = recorded(details, "country")
        .or_else(|| recorded(input, "country"))
        .unwrap_or_else(|| json!(project.market));
    let market =
        two_letters(&country).ok_or_else(|| Problem::conflict("bad_country", BAD_COUNTRY))?;
    let language = recorded(details, "language");
    if language.is_some_and(|language| language != json!(project.language)) {
        return Err(Problem::conflict("other_language", OTHER_LANGUAGE));
    }
    let location = location_of(recorded(input, "locationCode"))?;
    Ok(Source {
        keyword,
        market,
        location,
    })
}

/// A value the run recorded, where null counts as nothing, as `??` read it.
fn recorded(object: Option<&Map<String, Value>>, name: &str) -> Option<Value> {
    let value = object.and_then(|object| object.get(name))?;
    (!value.is_null()).then(|| value.clone())
}

/// The keyword of a finding of keywords: a text with no spaces around it, no control characters, and not too long.
fn trackable(observation: &Observation) -> Option<String> {
    let of_keywords = matches!(observation.kind.as_str(), "keyword" | "keyword-suggestion");
    let keyword = &observation.label;
    let is_clean = keyword.trim() == keyword && !keyword.chars().any(is_control);
    let fits = keyword.encode_utf16().count() <= LONGEST_KEYWORD;
    let usable = of_keywords && !keyword.is_empty() && is_clean && fits;
    usable.then(|| keyword.clone())
}

/// A control character as the old app read one: below a space, or delete.
const fn is_control(character: char) -> bool {
    character <= '\u{1f}' || character == '\u{7f}'
}

/// Two letters of a country, in capitals.
fn two_letters(country: &Value) -> Option<String> {
    let text = country.as_str()?;
    let letters = text.len() == 2 && text.chars().all(|letter| letter.is_ascii_alphabetic());
    letters.then(|| text.to_ascii_uppercase())
}

/// The location code of the run: none, or a whole number above zero given as a number or as digits.
fn location_of(raw: Option<Value>) -> Result<Option<i64>, Problem> {
    let Some(raw) = raw else {
        return Ok(None);
    };
    let bad = || Problem::conflict("bad_location", BAD_LOCATION);
    let number = match &raw {
        Value::Number(number) => number.as_i64().or_else(|| whole(number)),
        Value::String(text) if is_digits(text) => text.parse::<i64>().ok(),
        _ => None,
    };
    let number = number.filter(|number| (1..=LARGEST_SAFE).contains(number));
    number.map(Some).ok_or_else(bad)
}

fn is_digits(text: &str) -> bool {
    !text.is_empty() && text.chars().all(|digit| digit.is_ascii_digit())
}

/// A fraction that is a whole number a browser keeps exactly, such as 2840.0.
#[expect(
    clippy::cast_possible_truncation,
    reason = "the number is whole and within the safe range, so it converts exactly"
)]
fn whole(number: &serde_json::Number) -> Option<i64> {
    let value = number.as_f64()?;
    let safe = value.fract() == 0.0 && value.abs() <= 9_007_199_254_740_991.0;
    safe.then_some(value as i64)
}

/// A supplier of the workspace that can measure the rank of this keyword, with its devices.
fn rank_supplier(
    supplier: &Supplier,
    source: &Source,
    project: &Project,
    row: &run::Model,
) -> Option<RankSupplierView> {
    let PartView { on, configured, .. } = &supplier.0;
    let offer = supplier.offer(RANK).filter(|_| *on && *configured)?;
    let fields = &offer.fields.fields;
    let has = |name: &str, is_kind: fn(&FieldKind) -> bool| {
        fields
            .iter()
            .any(|field| field.name == name && is_kind(&field.kind))
    };
    let has_country = has("country", is_text);
    let has_location = has("locationCode", is_number);
    let id = supplier.0.manifest.saved_id();
    let other_market = source.market != project.market.to_ascii_uppercase();
    let location_fits = source.location.is_none() || (has_location && id == row.provider_id);
    if !has("keyword", is_text) || (other_market && !has_country) || !location_fits {
        return None;
    }
    let devices = devices_of(fields);
    let answered = |field: &Field| match field.name.as_str() {
        "keyword" => true,
        "country" => has_country,
        "locationCode" => has_location && source.location.is_some(),
        "device" => !devices.is_empty(),
        _ => false,
    };
    if fields
        .iter()
        .any(|field| field.required && !answered(field))
    {
        return None;
    }
    Some(RankSupplierView {
        id: id.to_owned(),
        name: supplier.0.manifest.title.clone(),
        devices,
        country_input: has_country,
    })
}

const fn is_text(kind: &FieldKind) -> bool {
    matches!(kind, FieldKind::Text { .. })
}

const fn is_number(kind: &FieldKind) -> bool {
    matches!(kind, FieldKind::Number { .. })
}

/// The devices of the select named `device`, or none.
fn devices_of(fields: &[Field]) -> Vec<String> {
    let device = fields.iter().find(|field| field.name == "device");
    let choices = device.and_then(|field| match &field.kind {
        FieldKind::Select {
            choices: Choices::Fixed(choices),
        } => Some(choices),
        _ => None,
    });
    let values = choices.into_iter().flatten();
    values.map(|choice| choice.value.clone()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_id_of_a_check_is_the_one_the_old_app_made() {
        let project = Uuid::from_u128(0x0b0e_1f6e_4c3a_4d55_9a3e_2f60_7c11_aa01);
        let run = Uuid::from_u128(0x7d0c_2b1e_0000_4000_8000_0000_0000_0001);
        let source = json!([run, 0, "made-up-serp", None::<String>]);
        let id = named_id(project, &format!("pinler/discovery/{source}"));
        assert_eq!(id.to_string(), "6f4ab702-8358-5e76-a0aa-419457627145");
    }

    #[test]
    fn a_location_is_a_whole_number_above_zero() {
        assert_eq!(location_of(None).ok(), Some(None));
        assert_eq!(location_of(Some(json!(2840))).ok(), Some(Some(2840)));
        assert_eq!(location_of(Some(json!("2840"))).ok(), Some(Some(2840)));
        assert_eq!(location_of(Some(json!(2840.0))).ok(), Some(Some(2840)));
        for bad in [
            json!(0),
            json!(-3),
            json!(1.5),
            json!("12a"),
            json!(""),
            json!(true),
        ] {
            let refused = location_of(Some(bad.clone())).err();
            let sentence = refused.map(|problem| problem.message);
            assert_eq!(sentence.as_deref(), Some(BAD_LOCATION), "{bad}");
        }
    }

    fn completed(input: Value, details: &Value) -> run::Model {
        let keyword = json!({ "kind": "keyword", "label": "espresso beans", "value": null, "details": details });
        run::Model {
            workspace_id: Uuid::from_u128(1),
            id: Uuid::from_u128(2),
            project_id: Uuid::from_u128(3),
            schedule_id: None,
            request_key: None,
            provider_id: "made-up-serp".to_owned(),
            capability: "find-keywords".to_owned(),
            input,
            series: String::new(),
            status: Status::Completed,
            error: None,
            observations: json!([keyword]),
            recommendations: json!([]),
            cost: None,
            created_at: ever_pinler_test_utils::TEST_NOW,
            started_at: None,
            completed_at: None,
            figures: 0,
            answers_order: None,
        }
    }

    fn harbor_cafe() -> Project {
        let [acme, _] = ever_pinler_test_utils::two_workspaces();
        Project {
            id: ever_pinler_projects_api::ProjectId(Uuid::from_u128(3)),
            workspace_id: acme.id,
            name: "Harbor Cafe".to_owned(),
            domain: "harbor-cafe.example.com".to_owned(),
            market: "US".to_owned(),
            language: "en".to_owned(),
            created_at: ever_pinler_test_utils::TEST_NOW,
        }
    }

    #[test]
    fn the_country_is_the_finding_s_then_the_run_s_then_the_project_s() {
        let project = harbor_cafe();
        let market = |input: Value, details: Value| {
            let row = completed(input, &details);
            source_of(&row, &project, 0).map(|source| source.market)
        };
        assert_eq!(
            market(json!({}), json!({ "country": "gb" }))
                .ok()
                .as_deref(),
            Some("GB")
        );
        assert_eq!(
            market(json!({ "country": "de" }), json!({ "country": null }))
                .ok()
                .as_deref(),
            Some("DE")
        );
        assert_eq!(market(json!({}), json!({})).ok().as_deref(), Some("US"));
        for bad in [json!("GBR"), json!(44), json!("g1")] {
            let refused = market(json!({}), json!({ "country": bad })).err();
            let sentence = refused.map(|problem| problem.message);
            assert_eq!(sentence.as_deref(), Some(BAD_COUNTRY));
        }
    }
}
