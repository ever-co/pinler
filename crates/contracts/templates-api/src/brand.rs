// SPDX-License-Identifier: Apache-2.0
//! The service `templates.brand@1`: what a project looks like, who stands behind it, and how it speaks.

use ever_pinler_approvals_api::Fingerprint;
use ever_pinler_core::contract;
use ever_pinler_projects_api::ProjectId;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::block::PictureId;
use crate::look::Colour;
use crate::voice::Voice;

ever_pinler_core::id_type!(
    /// One saved state of the brand kit of a project. It never changes.
    BrandId
);

/// What stands behind the texts of a mail, a form or a report.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum Background {
    /// White, and nearly black for whoever reads in the dark.
    #[default]
    White,
    /// A soft tone.
    Soft,
}

/// A link in the footer, such as the one to the imprint.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
pub struct FooterLink {
    /// What a reader sees, at most 40 characters.
    pub word: String,
    /// Where it leads, an `https` address.
    pub address: String,
}

/// Everything the kit says. A member nobody filled in is left out, and whoever reads the kit goes on without it.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
pub struct BrandValues {
    /// The name readers know, at most 120 characters. Until somebody sets it, the name of the project.
    pub name: String,
    /// The logo on white.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub logo: Option<PictureId>,
    /// The logo in the dark. Without it the other one stands on a light plate.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub logo_dark: Option<PictureId>,
    /// The colour of buttons and links.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub main_colour: Option<Colour>,
    /// The same in the dark.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub main_colour_dark: Option<Colour>,
    /// What stands behind the texts.
    #[serde(default)]
    pub background: Background,
    /// The face, by its name in the list of the module `templates`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub face: Option<String>,
    /// The legal name of whoever writes, at most 120 characters.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub legal_name: Option<String>,
    /// The postal address, at most 300 characters. A mail to an audience and a letter need one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub postal_address: Option<String>,
    /// What the law of the country asks for beside it, such as a register number, at most 300 characters.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub legal_line: Option<String>,
    /// One line in the footer, at most 200 characters.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub footer_line: Option<String>,
    /// At most four links in the footer.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub footer_links: Vec<FooterLink>,
}

impl BrandValues {
    /// A kit in which only the name is known.
    #[must_use]
    pub const fn named(name: String) -> Self {
        Self {
            name,
            logo: None,
            logo_dark: None,
            main_colour: None,
            main_colour_dark: None,
            background: Background::White,
            face: None,
            legal_name: None,
            postal_address: None,
            legal_line: None,
            footer_line: None,
            footer_links: Vec::new(),
        }
    }
}

/// The kit as it was saved once.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Brand {
    /// This state of it. Whoever froze a text with it asks for it again by this id.
    pub id: BrandId,
    /// Its number in the project, counted up from 1.
    pub number: u32,
    /// The mark of the values. It changes with each of them, and equal values have the same.
    pub mark: Fingerprint,
    /// What it says.
    pub values: BrandValues,
}

/// Whose kit is wanted.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct AskBrand {
    /// The project.
    pub project: ProjectId,
    /// The state that was saved under this id. Left out: the newest.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub version: Option<BrandId>,
}

/// Whose voice is wanted.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct AskVoice {
    /// The project.
    pub project: ProjectId,
}

contract! {
    /// What a project looks like and how it speaks. No other module keeps a logo or a colour of its own, and each goes on
    /// without this service as it did before.
    pub trait TemplateBrand = "templates.brand" @ 1, Service {
        /// The kit of a project, or nothing while nobody saved one or when there is no such version in this project.
        fn brand(AskBrand) -> Option<Brand> as "brand", resend Safe;
        /// How a project speaks, or nothing while nobody said it.
        fn voice(AskVoice) -> Option<Voice> as "voice", resend Safe;
    }
}

#[cfg(test)]
mod tests {
    use ever_pinler_core::contract::{Contract, Resend};
    use serde_json::json;

    use super::*;

    #[test]
    fn every_method_says_whether_it_is_asked_again() {
        let operations = <dyn TemplateBrand as Contract>::operations();
        let marks: Vec<(&str, Resend, bool)> = operations
            .iter()
            .map(|one| (one.name.as_str(), one.resend, one.in_transaction))
            .collect();
        let expected = [
            ("brand", Resend::Safe, false),
            ("voice", Resend::Safe, false),
        ];
        assert_eq!(marks, expected);
        let name = <dyn TemplateBrand as Contract>::CONTRACT.to_string();
        assert_eq!(name, "templates.brand@1");
    }

    #[test]
    fn what_nobody_filled_in_is_not_written() {
        let named = BrandValues::named("Acme".to_owned());
        let written = serde_json::to_value(&named).expect("JSON");
        assert_eq!(written, json!({ "name": "Acme", "background": "white" }));
        let back: BrandValues = serde_json::from_value(written).expect("values");
        assert_eq!(back, named);
    }
}
