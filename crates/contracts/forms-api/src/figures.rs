// SPDX-License-Identifier: Apache-2.0
//! How often a form was shown and filled in.

use ever_pinler_projects_api::ProjectId;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use time::Date;

use crate::form::FormId;

time::serde::format_description!(day, Date, "[year]-[month]-[day]");

/// For how many forms or versions one call answers at most.
pub const MAX_FIGURES: usize = 50;

/// The figures of some forms over some days.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct AskFigures {
    /// The project.
    pub project: ProjectId,
    /// The forms or versions, at most [`MAX_FIGURES`].
    pub of: Vec<FormOrVersion>,
    /// The first day, in UTC.
    #[serde(with = "day")]
    #[schemars(with = "String", extend("format" = "date"))]
    pub from: Date,
    /// The last day, in UTC.
    #[serde(with = "day")]
    #[schemars(with = "String", extend("format" = "date"))]
    pub until: Date,
}

/// A form, or one version of it.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, JsonSchema,
)]
pub struct FormOrVersion {
    /// The form.
    pub form: FormId,
    /// One of its versions. Left out: all together.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub version: Option<u32>,
}

/// The figures of a form.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct FormFigures {
    /// What they are about.
    pub of: FormOrVersion,
    /// How often the server gave out the page, without programs that are known. It says nothing about people.
    pub shown: Measured,
    /// How many answers came that are no spam.
    pub filled_in: Measured,
    /// How many answers look like spam.
    pub looked_like_spam: Measured,
}

/// A number, or why there is none. A page says "not measured" and never 0.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum Measured {
    /// It was counted.
    Number(u64),
    /// It was not.
    Not(NotMeasured),
}

/// Why a number is not measured.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum NotMeasured {
    /// The site of the project shows the form and sends the answers through its own server.
    YourSiteShowsIt,
    /// It never opened.
    NeverOpened,
}

impl Measured {
    /// The number, when there is one.
    #[must_use]
    pub const fn number(self) -> Option<u64> {
        match self {
            Self::Number(number) => Some(number),
            Self::Not(_) => None,
        }
    }
}
