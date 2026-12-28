// SPDX-License-Identifier: Apache-2.0
//! Where a place stands on the map of a searcher, seen from one point or from nine around it. Each point is one paid
//! search. When one fails, the points before it keep what they showed, and nothing more is sent.

mod form;
mod reading;

use ever_pinler_core::contract::Answer;
use ever_pinler_plugin_api::manifest::{Metering, Offer};
use ever_pinler_plugin_api::settings::{Choices, Field};
use ever_pinler_research_provider_api::{
    Observation, Observed, Plan, Project, RunRequest, RunResult,
};
use ever_pinler_stable_json::number;
use ever_pinler_supplier_evidence::{Details, observation};
use serde_json::json;

use crate::search::Supplier;

use self::form::{Grid, NINE_POINTS, ONE_POINT, Point, country};
use self::reading::{Reading, State};

pub(super) const KEY: &str = "local-grid";

pub(super) fn offer() -> Offer {
    let what = "Measure a place’s first-page Maps position from one or nine search locations. Each location uses one supplier call.";
    let sizes = Choices::plain(&[ONE_POINT, NINE_POINTS]);
    Offer::new(KEY, what)
        .fields(vec![
            Field::text("keyword", "Local search keyword").required(),
            Field::text("placeId", "Target Maps place ID").required(),
            Field::number("latitude", "Center latitude (−84 to 84)").required(),
            Field::number("longitude", "Center longitude (−180 to 180)").required(),
            Field::select("gridSize", "Grid size (1 or 9 supplier calls)", sizes).required(),
            Field::whole("spacingMeters", "Point spacing in meters (100–2,000)").placeholder("500"),
            Field::whole("zoom", "Map zoom (3–21)").placeholder("15"),
        ])
        .metering(Metering::PerCall)
}

pub(super) fn plan(request: &RunRequest) -> Answer<Plan> {
    let grid = Grid::read(&request.input)?;
    Ok(Plan::per_call(u64::from(grid.width * grid.width)))
}

pub(super) async fn run(supplier: &Supplier, request: &RunRequest) -> Answer<RunResult> {
    let grid = Grid::read(&request.input)?;
    let mut seen = Vec::new();
    let mut is_stopped = false;
    for point in grid.points() {
        let reading = if is_stopped {
            Reading::of_none()
        } else {
            let answer = supplier
                .search(&grid.parameters(&request.project, &point))
                .await;
            Reading::of_answer(answer, &grid.place_id)
        };
        is_stopped = is_stopped || reading.is_failure;
        seen.push((point, reading));
    }
    Ok(grid.result(&request.project, seen))
}

impl Grid {
    fn result(&self, project: &Project, seen: Vec<(Point, Reading)>) -> RunResult {
        let count = |states: &[State]| {
            let of_them = seen
                .iter()
                .filter(|(_, reading)| states.contains(&reading.state));
            of_them.count() as u64
        };
        let planned = u64::from(self.width * self.width);
        let resolved = count(&[State::Ranked, State::Absent]);
        let matched = count(&[State::Ranked, State::WithoutPosition]);
        let unattempted = count(&[State::NotAttempted]);
        let coverage = if resolved == planned {
            "complete"
        } else if resolved > 0 || matched > 0 {
            "partial"
        } else {
            "unavailable"
        };
        let center = json!({
            "latitude": number(self.latitude + 0.0),
            "longitude": number(self.longitude + 0.0),
        });
        let size = if self.width == 1 {
            ONE_POINT
        } else {
            NINE_POINTS
        };
        let details = Details::new()
            .with("keyword", self.keyword.as_str())
            .with("targetPlaceId", self.place_id.as_str())
            .with("gridSize", size)
            .with("spacingMeters", self.spacing)
            .with("center", center)
            .with("zoom", self.zoom)
            .with("country", country(project))
            .with("language", project.language.as_str())
            .with("resultPage", 1)
            .with("plannedCalls", planned)
            .with("attemptedCalls", planned - unattempted)
            .with("resolvedPoints", resolved)
            .with("matchedPoints", matched)
            .with("rankedPoints", count(&[State::Ranked]))
            .with("unknownPositions", planned - resolved)
            .with("unattemptedPoints", unattempted);
        let whole = Observation {
            value: Some(Observed::Text(coverage.to_owned())),
            ..observation("local-grid-coverage", "Local map grid coverage", details)
        };
        let points = seen
            .into_iter()
            .map(|(point, reading)| self.told(&point, reading));
        RunResult {
            observations: std::iter::once(whole).chain(points).collect(),
            ..RunResult::default()
        }
    }

    fn told(&self, point: &Point, reading: Reading) -> Observation {
        let label = format!(
            "{} · row {}, column {}",
            self.keyword, point.row, point.column
        );
        let details = Details::new()
            .with("row", point.row)
            .with("column", point.column)
            .with("latitude", number(point.latitude))
            .with("longitude", number(point.longitude))
            .with("targetPlaceId", self.place_id.as_str())
            .with("zoom", self.zoom)
            .with("state", reading.state.words())
            .and(reading.evidence);
        Observation {
            value: reading.rank.map(|rank| Observed::Number(rank.into())),
            url: reading.url,
            ..observation("local-grid-point", label, details)
        }
    }
}
