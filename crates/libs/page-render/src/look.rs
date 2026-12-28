// SPDX-License-Identifier: Apache-2.0
//! What a form chooses for its page. Everything else comes from the brand of the project.

use ever_pinler_form_check::InLanguages;
use ever_pinler_templates_api::PictureId;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// The look of one page.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Look {
    /// Where the form stands.
    #[serde(default)]
    pub form: FormPlace,
    /// Light or dark.
    #[serde(default)]
    pub scheme: Scheme,
    /// The picture on top.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub picture: Option<TopPicture>,
}

/// Where the form stands on a wide screen. On a narrow one everything stands below each other.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum FormPlace {
    /// Below the text before it.
    #[default]
    Under,
    /// Beside the text before it.
    Beside,
}

/// Whether a page is light or dark.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum Scheme {
    /// As the device of the visitor is set.
    #[default]
    Device,
    /// Always light.
    Light,
    /// Always dark.
    Dark,
}

/// A picture above everything.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct TopPicture {
    /// Which one.
    pub picture: PictureId,
    /// What it shows, in words. Empty when it only decorates.
    #[serde(default, skip_serializing_if = "InLanguages::is_empty")]
    pub words: InLanguages,
}
