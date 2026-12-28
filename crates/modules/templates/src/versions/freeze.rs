// SPDX-License-Identifier: Apache-2.0
//! Saving a version: the words as they stand now, with the mark of everything a reader gets.

use std::collections::BTreeSet;

use ever_pinler_approval_mark::mark;
use ever_pinler_approvals_api::PurposeKind;
use ever_pinler_db::{DbErr, TenantTxn};
use ever_pinler_templates_api::{
    Block, Blocks, Content, FieldName, Line, TemplateKind, TemplateText,
};
use sea_orm::ActiveValue::Set;
use sea_orm::entity::prelude::*;
use sea_orm::{IntoActiveModel as _, QueryOrder as _};
use serde::Serialize;
use serde_json::json;
use time::Date;

use crate::aside::aside;
use crate::checks::{About, Book, check};
use crate::items::Moment;
use crate::tables::kinds::{StoredKind, StoredPurpose};
use crate::tables::{item, version, version_picture};
use crate::texts::StoredWords;

use super::room::{size_of, taken};

/// How many versions a template gets in one language. The numbers go on when old ones are removed.
pub(crate) const MOST_VERSIONS: i32 = 1_000;

/// What is saved.
#[derive(Debug)]
pub(crate) struct Save<'a> {
    pub(crate) id: Uuid,
    pub(crate) item: &'a item::Model,
    pub(crate) language: &'a str,
    pub(crate) words: StoredWords,
    /// How many bytes its workspace may keep.
    pub(crate) most: i64,
}

/// Why the words are no version.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum NotSaved {
    /// The template has as many as it can have in this language.
    TooMany,
    /// The workspace keeps as many bytes as it may.
    NoRoom,
}

/// Everything a reader gets, as the mark covers it. A picture is among the blocks. The look comes in with the brand kit,
/// and the marks from before stay the same, because a member nobody uses is left out.
#[derive(Serialize)]
struct Reads<'a> {
    language: &'a str,
    purpose: PurposeKind,
    subject: &'a Line,
    preview: &'a Line,
    blocks: &'a Blocks,
}

/// Words with their mark and what the rules found.
struct LookedAt {
    words: TemplateText,
    mark: String,
    findings: Json,
    dated: Date,
}

impl LookedAt {
    fn new(words: StoredWords, kind: StoredKind, language: &str) -> Result<Self, DbErr> {
        let words = words.read()?;
        let reads = Reads {
            language,
            purpose: TemplateKind::from(kind).purpose(),
            subject: &words.subject,
            preview: &words.preview,
            blocks: &words.body,
        };
        let mark = mark(&reads).map_err(|error| DbErr::Json(error.to_string()))?;
        let mark = mark.as_str().to_owned();
        let book = Book::built_in()?;
        let about = About {
            kind,
            purpose: StoredPurpose::of(kind),
            language,
        };
        let findings = serde_json::to_value(check(book, &words, &about));
        Ok(Self {
            mark,
            findings: findings.map_err(|error| DbErr::Json(error.to_string()))?,
            dated: book.dated,
            words,
        })
    }
}

/// Saves the words as a version nobody said yes to. When they are those of the newest version of the language, that one
/// is the answer and nothing is saved. The template is held, so nobody else takes the next number. The room is counted
/// right before the version goes in, and two saves in the same moment can pass the limit by one text.
pub(crate) async fn freeze(
    txn: &TenantTxn,
    save: Save<'_>,
    moment: &Moment,
) -> Result<Result<version::Model, NotSaved>, DbErr> {
    let (kind, language) = (save.item.kind, save.language.to_owned());
    let words = save.words.clone();
    let LookedAt {
        words,
        mark,
        findings,
        dated,
    } = aside(move || LookedAt::new(words, kind, &language)).await??;
    let StoredWords {
        subject,
        preview,
        blocks,
    } = save.words;
    let size = size_of(&[&subject, &preview, &blocks, &findings]);
    let mut saved = version::Model {
        workspace_id: save.item.workspace_id,
        id: save.id,
        item_id: save.item.id,
        language: save.language.to_owned(),
        number: 1,
        purpose: StoredPurpose::of(kind),
        subject,
        preview,
        blocks,
        brand_id: None,
        brand_own: json!({}),
        fields: names(&words),
        mark,
        findings: Some(findings),
        rules_dated: Some(dated),
        size,
        key: None,
        created_by: moment.by.clone(),
        created_at: moment.at,
    };
    if let Some(newest) = newest(txn, save.item, save.language).await? {
        if newest.mark == saved.mark {
            return Ok(Ok(newest));
        }
        if newest.number >= MOST_VERSIONS {
            return Ok(Err(NotSaved::TooMany));
        }
        saved.number = newest.number + 1;
    }
    if taken(txn).await? + i64::from(size) > save.most {
        return Ok(Err(NotSaved::NoRoom));
    }
    let row = saved.clone().into_active_model().reset_all();
    let row = version::Entity::insert(row);
    row.exec_without_returning(txn.conn()).await?;
    add_pictures(txn, &saved, &words).await?;
    Ok(Ok(saved))
}

async fn add_pictures(
    txn: &TenantTxn,
    version: &version::Model,
    words: &TemplateText,
) -> Result<(), DbErr> {
    let pictures = pictures(&words.body.blocks);
    if pictures.is_empty() {
        return Ok(());
    }
    let rows = pictures
        .into_iter()
        .map(|picture| version_picture::ActiveModel {
            workspace_id: Set(version.workspace_id),
            version_id: Set(version.id),
            picture_id: Set(picture),
        });
    let rows = version_picture::Entity::insert_many(rows);
    rows.exec_without_returning(txn.conn()).await?;
    Ok(())
}

/// The newest version of a language.
async fn newest(
    txn: &TenantTxn,
    item: &item::Model,
    language: &str,
) -> Result<Option<version::Model>, DbErr> {
    version::Entity::find()
        .filter(version::Column::WorkspaceId.eq(item.workspace_id))
        .filter(version::Column::ItemId.eq(item.id))
        .filter(version::Column::Language.eq(language))
        .order_by_desc(version::Column::Number)
        .one(txn.conn())
        .await
}

fn names(words: &TemplateText) -> Vec<String> {
    words.fields().iter().map(FieldName::to_string).collect()
}

/// The pictures of a text, each once.
fn pictures(blocks: &[Block]) -> BTreeSet<Uuid> {
    let mut found = BTreeSet::new();
    for block in blocks {
        match &block.content {
            Content::Picture { picture, .. } => {
                found.insert(picture.0);
            }
            Content::Columns { columns } => {
                for column in columns {
                    found.extend(pictures(column));
                }
            }
            _ => {}
        }
    }
    found
}
