// SPDX-License-Identifier: Apache-2.0
//! The form of a grid, and the points it stands for.

use std::f64::consts::PI;

use ever_pinler_core::contract::{Answer, CallError};
use ever_pinler_research_provider_api::Project;
use ever_pinler_stable_json::number_text;
use ever_pinler_supplier_evidence::is_country;
use ever_pinler_supplier_evidence::values::{number, text};
use ever_pinler_text_rules::characters::{is_space, trim};
use ever_pinler_text_rules::length::characters;
use serde_json::{Map, Value};

use super::super::LONGEST_SEARCH;
use crate::search::Parameters;

pub(super) const ONE_POINT: &str = "1x1";
pub(super) const NINE_POINTS: &str = "3x3";
const LONGEST_PLACE_ID: usize = 512;
const USUAL_SPACING: u32 = 500;
const USUAL_ZOOM: u32 = 15;
/// The mean radius of the earth in metres.
const EARTH: f64 = 6_371_008.8;
const RADIAN: f64 = PI / 180.0;

/// The points to look from.
pub(super) struct Grid {
    pub(super) keyword: String,
    pub(super) place_id: String,
    pub(super) latitude: f64,
    pub(super) longitude: f64,
    /// How many points stand in a row.
    pub(super) width: u32,
    pub(super) spacing: u32,
    pub(super) zoom: u32,
}

impl Grid {
    pub(super) fn read(input: &Map<String, Value>) -> Answer<Self> {
        let words = |name: &str, longest| {
            let text = trim(text(input.get(name)));
            (!text.is_empty() && characters(text) <= longest).then(|| text.to_owned())
        };
        let degrees = |name: &str, most: f64| {
            let degrees = input.get(name).and_then(Value::as_f64)?;
            (-most..=most).contains(&degrees).then_some(degrees)
        };
        let whole = |name: &str, usual: u32, least: u32, most: u32| {
            if !input.contains_key(name) {
                return Some(usual);
            }
            let given = number(input.get(name))?.as_u64();
            let given = given.and_then(|given| u32::try_from(given).ok());
            given.filter(|given| (least..=most).contains(given))
        };
        let keyword = words("keyword", LONGEST_SEARCH);
        let place_id = words("placeId", LONGEST_PLACE_ID).filter(|id| !id.contains(is_space));
        let latitude = degrees("latitude", 84.0);
        let longitude = degrees("longitude", 180.0);
        let width = match text(input.get("gridSize")) {
            ONE_POINT => Some(1),
            NINE_POINTS => Some(3),
            _ => None,
        };
        let spacing = whole("spacingMeters", USUAL_SPACING, 100, 2000);
        let zoom = whole("zoom", USUAL_ZOOM, 3, 21);
        let wrong = [
            ("keyword", keyword.is_none()),
            ("placeId", place_id.is_none()),
            ("latitude", latitude.is_none()),
            ("longitude", longitude.is_none()),
            ("gridSize", width.is_none()),
            ("spacingMeters", spacing.is_none()),
            ("zoom", zoom.is_none()),
        ];
        let grid = || {
            Some(Self {
                keyword: keyword?,
                place_id: place_id?,
                latitude: latitude?,
                longitude: longitude?,
                width: width?,
                spacing: spacing?,
                zoom: zoom?,
            })
        };
        grid().ok_or_else(|| {
            let wrong = wrong.iter().filter(|(_, is_wrong)| *is_wrong);
            let wrong: Vec<&str> = wrong.map(|(name, _)| *name).collect();
            let sentence = format!("Check the local grid inputs: {}.", wrong.join(", "));
            CallError::permanent("invalid_input", sentence.clone()).person(sentence)
        })
    }

    /// Row by row from the north, each from the west.
    pub(super) fn points(&self) -> Vec<Point> {
        let places =
            (0..self.width).flat_map(|row| (0..self.width).map(move |column| (row, column)));
        places
            .map(|(row, column)| self.point(row, column))
            .collect()
    }

    /// The point is reached from the center along a great circle.
    fn point(&self, row: u32, column: u32) -> Point {
        let middle = (f64::from(self.width) - 1.0) / 2.0;
        let spacing = f64::from(self.spacing);
        let north = (middle - f64::from(row)) * spacing;
        let east = (f64::from(column) - middle) * spacing;
        let distance = north.hypot(east) / EARTH;
        let bearing = east.atan2(north);
        let start = self.latitude * RADIAN;
        let end = start.sin() * distance.cos() + start.cos() * distance.sin() * bearing.cos();
        let end = end.asin();
        let turn = (bearing.sin() * distance.sin() * start.cos())
            .atan2(distance.cos() - start.sin() * end.sin());
        let longitude = (self.longitude + turn / RADIAN + 540.0) % 360.0 - 180.0;
        Point {
            row: row + 1,
            column: column + 1,
            latitude: six_places(end / RADIAN),
            longitude: six_places(longitude),
        }
    }

    pub(super) fn parameters(&self, project: &Project, point: &Point) -> Parameters {
        let from = format!(
            "@{},{},{}z",
            number_text(point.latitude),
            number_text(point.longitude),
            self.zoom
        );
        let mut parameters = vec![
            ("engine", "google_maps".to_owned()),
            ("q", self.keyword.clone()),
            ("hl", project.language.clone()),
            ("page", "1".to_owned()),
            ("ll", from),
        ];
        parameters.extend(country(project).map(|country| ("gl", country)));
        parameters
    }
}

/// A place to look from.
pub(super) struct Point {
    pub(super) row: u32,
    pub(super) column: u32,
    pub(super) latitude: f64,
    pub(super) longitude: f64,
}

/// Six places behind the point are ten centimetres on the ground. The sum with zero takes the sign off a zero.
fn six_places(degrees: f64) -> f64 {
    let written = format!("{degrees:.6}");
    written.parse().unwrap_or(degrees) + 0.0
}

/// The code of the market in small letters, when it is one.
pub(super) fn country(project: &Project) -> Option<String> {
    is_country(&project.market).then(|| project.market.to_ascii_lowercase())
}
