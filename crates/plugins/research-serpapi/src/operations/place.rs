// SPDX-License-Identifier: Apache-2.0
//! Where a search is made.

use ever_pinler_plugin_api::settings::Field;
use ever_pinler_research_provider_api::Project;
use ever_pinler_supplier_evidence::{InputCheck, is_country};

const COUNTRY: &str = "Country code (if different from project)";

pub(super) fn field() -> Field {
    Field::text("country", COUNTRY).says_optional()
}

/// The country a person chose, else the market of the project. A market that is no code of a country, such as `Madrid`,
/// is sent as the name of a place.
#[derive(Debug, Clone)]
pub(super) struct Place {
    /// The market, as it is reported.
    pub(super) market: String,
    /// The code of the country in small letters.
    pub(super) country: Option<String>,
}

impl Place {
    pub(super) fn read(check: &mut InputCheck<'_>, project: &Project) -> Self {
        match check.country("country", COUNTRY) {
            Some(chosen) => Self {
                market: chosen.to_ascii_uppercase(),
                country: Some(chosen),
            },
            None => Self {
                market: project.market.clone(),
                country: is_country(&project.market).then(|| project.market.to_ascii_lowercase()),
            },
        }
    }

    pub(super) fn parameter(&self) -> (&'static str, String) {
        match &self.country {
            Some(country) => ("gl", country.clone()),
            None => ("location", self.market.clone()),
        }
    }
}
