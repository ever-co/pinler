// SPDX-License-Identifier: Apache-2.0
//! A saved version of a text.

use ever_pinler_approvals_api::{Approval, Fingerprint};
use ever_pinler_core::actor::Actor;
use ever_pinler_core::language::Language;
use ever_pinler_core::record::RecordRef;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use time::OffsetDateTime;

use crate::field::FieldName;
use crate::kind::TemplateKind;
use crate::look::OwnBrand;
use crate::text::TemplateText;

ever_pinler_core::id_type!(
    /// A template: one text with all its versions and languages.
    TemplateId
);
ever_pinler_core::id_type!(
    /// A saved version of a template. It never changes.
    VersionId
);

/// Whether a version may be sent.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum VersionState {
    /// Nobody said yes to it.
    NotApproved,
    /// A person said yes to it.
    Approved,
    /// A person said yes, and took it back since.
    Withdrawn,
}

/// What others know of a version.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Version {
    /// The version.
    pub id: VersionId,
    /// Its template.
    pub template: TemplateId,
    /// What the template is for.
    pub kind: TemplateKind,
    /// The record it belongs to, for a text another module keeps here.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub owner: Option<RecordRef>,
    /// Its number in its language, from 1.
    pub number: u32,
    /// Its language, where the template says one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub language: Option<Language>,
    /// Whether it may be sent.
    pub state: VersionState,
    /// The mark of everything a reader gets of it: words, pictures, look and footer.
    pub mark: Fingerprint,
    /// The fields it names.
    pub fields: Vec<FieldName>,
    /// The yes to it, a withdrawn one too.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub approval: Option<Approval>,
}

/// A version with its words.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct SavedVersion {
    /// What others know of it.
    pub version: Version,
    /// Its words.
    pub text: TemplateText,
    /// What its owner has of its own in how it looks.
    #[serde(default)]
    pub brand: OwnBrand,
    /// Who saved it.
    pub saved_by: Actor,
    /// When.
    #[serde(with = "time::serde::rfc3339")]
    #[schemars(with = "String", extend("format" = "date-time"))]
    pub saved_at: OffsetDateTime,
}
