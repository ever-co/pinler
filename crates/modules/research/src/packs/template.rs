// SPDX-License-Identifier: Apache-2.0
//! A text of a pack with the fields of a project in it: `{{name}}`, `{{domain}}`, `{{market}}` and `{{language}}`.

use ever_pinler_projects_api::Project;

/// The text names a field no project has.
pub(super) const UNKNOWN_FIELD: &str = "Unknown project field in a research pack.";

/// Why a text cannot be read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Wrong {
    UnknownField,
    /// Braces that name no field.
    Malformed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ProjectField {
    Name,
    Domain,
    Market,
    Language,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Piece {
    Text(String),
    Field(ProjectField),
}

/// The text as it was written, and in pieces.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Template {
    written: String,
    pieces: Vec<Piece>,
}

impl Template {
    /// Takes the text apart. Every `{{` and `}}` in it has to belong to a field.
    pub(super) fn read(written: &str) -> Result<Self, Wrong> {
        let mut pieces = Vec::new();
        let mut rest = written;
        while let Some(end) = rest.find("}}") {
            let (named, after) = (&rest[..end], &rest[end + 2..]);
            let (before, key) = named.rsplit_once("{{").ok_or(Wrong::Malformed)?;
            if before.contains("{{") || key.is_empty() || key.contains('{') || key.contains('}') {
                return Err(Wrong::Malformed);
            }
            pieces.push(Piece::Text(before.to_owned()));
            pieces.push(Piece::Field(field(key)?));
            rest = after;
        }
        if rest.contains("{{") {
            return Err(Wrong::Malformed);
        }
        pieces.push(Piece::Text(rest.to_owned()));
        Ok(Self {
            written: written.to_owned(),
            pieces,
        })
    }

    /// The text before anything is filled in.
    pub(super) fn written(&self) -> &str {
        &self.written
    }

    /// The text for a project.
    pub(super) fn fill(&self, project: &Project) -> String {
        let text = |piece: &Piece| -> String {
            match piece {
                Piece::Text(text) => text.clone(),
                Piece::Field(ProjectField::Name) => project.name.clone(),
                Piece::Field(ProjectField::Domain) => project.domain.clone(),
                Piece::Field(ProjectField::Market) => project.market.clone(),
                Piece::Field(ProjectField::Language) => project.language.clone(),
            }
        };
        self.pieces.iter().map(text).collect()
    }
}

fn field(key: &str) -> Result<ProjectField, Wrong> {
    match key {
        "name" => Ok(ProjectField::Name),
        "domain" => Ok(ProjectField::Domain),
        "market" => Ok(ProjectField::Market),
        "language" => Ok(ProjectField::Language),
        _ => Err(Wrong::UnknownField),
    }
}
