// SPDX-License-Identifier: Apache-2.0
//! The texts people agree to. A text is never changed: another text is another row. Only a person approves one, and
//! only an approved one is shown to anybody.

use std::collections::BTreeMap;

use ever_pinler_core::contract::CallError;
use ever_pinler_core::language::Language;
use ever_pinler_db::DbErr;
use ever_pinler_subscribers_api::{ConsentText, ConsentTextId};
use sea_orm::entity::prelude::*;
use time::OffsetDateTime;

use crate::tables::{consent_approval, consent_text};
use crate::work::{Halt, Work};

/// The yes to a text, and until when it held.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Yes {
    text: Uuid,
    until: Option<OffsetDateTime>,
}

impl Yes {
    fn held_at(&self, at: OffsetDateTime) -> bool {
        self.until.is_none_or(|end| at < end)
    }
}

async fn of_audience(work: &Work<'_>, audience: Uuid) -> Result<Vec<consent_text::Model>, DbErr> {
    use consent_text::Column as C;
    consent_text::Entity::find()
        .filter(C::WorkspaceId.eq(work.workspace()))
        .filter(C::AudienceId.eq(audience))
        .all(work.txn.conn())
        .await
}

/// Every yes to one of these texts.
async fn yes_to(work: &Work<'_>, texts: impl IntoIterator<Item = Uuid>) -> Result<Vec<Yes>, DbErr> {
    use consent_approval::Column as C;
    let rows = consent_approval::Entity::find()
        .filter(C::WorkspaceId.eq(work.workspace()))
        .filter(C::TextId.is_in(texts))
        .all(work.txn.conn())
        .await?;
    let taken_back: BTreeMap<Uuid, OffsetDateTime> = rows
        .iter()
        .filter_map(|row| Some((row.withdraws?, row.at)))
        .collect();
    let given = rows.iter().filter(|row| row.withdraws.is_none());
    let given = given.map(|row| Yes {
        text: row.text_id,
        until: taken_back.get(&row.id).copied(),
    });
    Ok(given.collect())
}

/// The texts a form shows: of each language the approved one with the highest number.
pub(crate) async fn shown(work: &Work<'_>, audience: Uuid) -> Result<Vec<ConsentText>, Halt> {
    let texts = of_audience(work, audience).await?;
    let given = yes_to(work, texts.iter().map(|text| text.id)).await?;
    let is_approved = |text: &consent_text::Model| {
        let mut theirs = given.iter().filter(|yes| yes.text == text.id);
        theirs.any(|yes| yes.until.is_none())
    };
    let mut newest: BTreeMap<String, consent_text::Model> = BTreeMap::new();
    for text in texts.into_iter().filter(is_approved) {
        let is_older = newest
            .get(&text.language)
            .is_some_and(|known| known.number > text.number);
        if !is_older {
            newest.insert(text.language.clone(), text);
        }
    }
    newest.into_values().map(told).collect()
}

fn told(row: consent_text::Model) -> Result<ConsentText, Halt> {
    let language = Language::parse(row.language).map_err(|error| {
        let log = format!("a text of an audience has no language: {error}");
        CallError::permanent("bad_language", log)
    })?;
    Ok(ConsentText {
        id: ConsentTextId(row.id),
        language,
        text: row.text,
    })
}

/// Whether somebody could agree to this text of an audience at that time. A form they opened may still show an older one.
pub(crate) async fn was_shown(
    work: &Work<'_>,
    audience: Uuid,
    text: ConsentTextId,
    at: OffsetDateTime,
) -> Result<bool, DbErr> {
    let texts = of_audience(work, audience).await?;
    if texts.iter().all(|one| one.id != text.uuid()) {
        return Ok(false);
    }
    let given = yes_to(work, [text.uuid()]).await?;
    Ok(given.iter().any(|yes| yes.held_at(at)))
}
