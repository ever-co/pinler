// SPDX-License-Identifier: Apache-2.0
//! Takes over a piece of a list from elsewhere, once for each key.

use ever_pinler_core::contract::CallError;
use ever_pinler_delivery_api::{ImportEntries, ImportOrigin, ImportedEntries};
use sea_orm::ActiveValue::Set;
use sea_orm::Condition;
use sea_orm::entity::prelude::*;
use sea_orm::sea_query::OnConflict;

use super::add::{About, Noted};
use super::marks::{Marks, Name};
use super::{DoNotWrite, Halt};
use crate::tables::import_piece;

impl DoNotWrite<'_> {
    /// Notes every line of a piece. One that was taken over before is answered as it was then.
    pub(crate) async fn import(
        &self,
        people: Vec<About>,
        asked: &ImportEntries,
    ) -> Result<ImportedEntries, Halt> {
        let marks = Marks::of(self.cx, self.txn).await?;
        let lines = serde_json::to_string(&(&asked.origin, &asked.entries))
            .map_err(|error| DbErr::Json(error.to_string()))?;
        let lines = Name::Lines(&lines);
        let own = import_piece::ActiveModel {
            workspace_id: Set(self.txn.scope().workspace().uuid()),
            id: Set(self.cx.ids().next()),
            project_id: Set(asked.project.uuid()),
            key: Set(asked.key.clone()),
            lines: Set(marks.own(&lines)),
            new: Set(0),
            stopped: Set(0),
            taken_at: Set(self.cx.now()),
        };
        // Of two that send the same piece at once the second waits here, and then reads what the first one made of it.
        let once = OnConflict::new().do_nothing().to_owned();
        let written = import_piece::Entity::insert(own)
            .on_conflict(once)
            .exec_without_returning(self.txn.conn())
            .await?;
        if written == 0 {
            return self.imported_before(&marks, &lines, asked).await;
        }
        let noted: Vec<Noted> = people
            .into_iter()
            .zip(&asked.entries)
            .map(|(about, line)| Noted {
                about,
                project: asked.project,
                level: line.level,
                reason: line.reason,
                happened_at: line.on.map(|day| day.midnight().assume_utc()),
                because: None,
                piece: Some(asked.key.clone()),
                origin: words_of(&asked.origin),
                note: line.note.clone(),
                by: asked.actor.clone(),
            })
            .collect();
        let added = self.note(&marks, &noted).await?;
        let new = added.iter().filter(|one| one.is_new).count();
        self.count(asked, new).await?;
        Ok(ImportedEntries {
            new: new as u64,
            // No message waits here yet.
            stopped: 0,
        })
    }

    async fn imported_before(
        &self,
        marks: &Marks,
        lines: &Name<'_>,
        asked: &ImportEntries,
    ) -> Result<ImportedEntries, Halt> {
        let before = import_piece::Entity::find()
            .filter(self.this_piece(asked))
            .one(self.txn.conn())
            .await?;
        let before = before.filter(|before| marks.every(lines).contains(&before.lines));
        let before = before.ok_or_else(|| {
            let log = "a piece of a list with this key had other lines before";
            Halt::Mistake(CallError::permanent("key_in_use", log))
        })?;
        Ok(ImportedEntries {
            new: before.new.unsigned_abs(),
            stopped: before.stopped.unsigned_abs(),
        })
    }

    fn this_piece(&self, asked: &ImportEntries) -> Condition {
        use import_piece::Column as C;
        Condition::all()
            .add(C::WorkspaceId.eq(self.txn.scope().workspace().uuid()))
            .add(C::ProjectId.eq(asked.project.uuid()))
            .add(C::Key.eq(asked.key.clone()))
    }

    async fn count(&self, asked: &ImportEntries, new: usize) -> Result<(), DbErr> {
        let new = i64::try_from(new).unwrap_or(i64::MAX);
        import_piece::Entity::update_many()
            .col_expr(import_piece::Column::New, Expr::value(new))
            .filter(self.this_piece(asked))
            .exec(self.txn.conn())
            .await
            .map(drop)
    }
}

/// Where a list comes from, as a person reads it beside its entries.
fn words_of(origin: &ImportOrigin) -> Option<String> {
    match origin {
        ImportOrigin::List(words) => Some(words.clone()),
        _ => None,
    }
}
