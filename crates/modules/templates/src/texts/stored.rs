// SPDX-License-Identifier: Apache-2.0
//! The words of a text in the three columns that a draft and a version have for them.

use ever_pinler_db::DbErr;
use ever_pinler_templates_api::{Blocks, Line, TemplateText};
use sea_orm::entity::prelude::Json;
use serde::Serialize;
use serde::de::DeserializeOwned;

use super::tidy::tidy;
use crate::tables::{text, version};
use crate::versions::room::size_of;

/// The three columns.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct StoredWords {
    pub(crate) subject: Json,
    pub(crate) preview: Json,
    pub(crate) blocks: Json,
}

impl StoredWords {
    pub(crate) fn of(words: TemplateText) -> Result<Self, DbErr> {
        let words = tidy(words);
        Ok(Self {
            subject: written(&words.subject)?,
            preview: written(&words.preview)?,
            blocks: written(&words.body)?,
        })
    }

    /// A text without a word.
    pub(crate) fn empty() -> Result<Self, DbErr> {
        let nothing = TemplateText {
            subject: Line::new(),
            preview: Line::new(),
            body: Blocks::default(),
        };
        Self::of(nothing)
    }

    pub(crate) fn of_draft(draft: &text::Model) -> Self {
        Self {
            subject: draft.subject.clone(),
            preview: draft.preview.clone(),
            blocks: draft.blocks.clone(),
        }
    }

    pub(crate) fn of_version(version: &version::Model) -> Self {
        Self {
            subject: version.subject.clone(),
            preview: version.preview.clone(),
            blocks: version.blocks.clone(),
        }
    }

    /// What a row with these words takes, in bytes.
    pub(crate) fn size(&self) -> i32 {
        size_of(&[&self.subject, &self.preview, &self.blocks])
    }

    pub(crate) fn read(self) -> Result<TemplateText, DbErr> {
        Ok(TemplateText {
            subject: read(self.subject)?,
            preview: read(self.preview)?,
            body: read(self.blocks)?,
        })
    }
}

fn written(value: &impl Serialize) -> Result<Json, DbErr> {
    serde_json::to_value(value).map_err(|error| DbErr::Json(error.to_string()))
}

fn read<T: DeserializeOwned>(value: Json) -> Result<T, DbErr> {
    serde_json::from_value(value).map_err(|error| DbErr::Json(error.to_string()))
}
