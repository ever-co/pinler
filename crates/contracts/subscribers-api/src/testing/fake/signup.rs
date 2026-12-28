// SPDX-License-Identifier: Apache-2.0
//! How people join in memory.

use std::sync::{Arc, PoisonError};

use async_trait::async_trait;
use ever_pinler_core::contract::{Answer, Call, CallError};
use ever_pinler_core::language::Language;
use ever_pinler_core::problem::Problem;
use ever_pinler_core::transaction::Transaction;
use ever_pinler_test_utils::{CountedIds, FakeTransaction};

use super::{FakeSubscribers, State};
use crate::{
    AskConsentTexts, AudienceId, ConsentText, ConsentTextId, Join, SIGNUP_KEY_LENGTH,
    SubscriberSignup, audience_closed, audience_not_found, signup_key_in_use, unknown_consent_text,
};

impl FakeSubscribers {
    /// Somebody of the team approved a text for an audience. It takes the place of the one before it in its language.
    pub fn approve_text(
        &self,
        audience: AudienceId,
        language: Language,
        text: &str,
    ) -> ConsentTextId {
        let mut state = self.state();
        let id = ConsentTextId(CountedIds::nth(0x7E7_0000 + state.texts.len() as u64));
        let text = ConsentText {
            id,
            language,
            text: text.to_owned(),
        };
        state.texts.push((audience, text));
        id
    }

    /// Every sign-up that was taken, in order.
    #[must_use]
    pub fn joined(&self) -> Vec<Join> {
        let state = self.state();
        state.joined.iter().map(|(_, join)| join.clone()).collect()
    }
}

impl State {
    fn newest_texts(&self, audience: AudienceId) -> Vec<ConsentText> {
        let mut newest: Vec<ConsentText> = Vec::new();
        let own = self.texts.iter().rev().filter(|(of, _)| *of == audience);
        for (_, text) in own {
            if newest.iter().all(|one| one.language != text.language) {
                newest.push(text.clone());
            }
        }
        newest.sort_by(|one, other| one.language.as_str().cmp(other.language.as_str()));
        newest
    }

    fn refusal(&self, join: &Join) -> Option<Problem> {
        let mut audiences = self.audiences.iter();
        let row = audiences.find(|row| row.audience.id == join.audience);
        if row.is_some_and(|row| !row.audience.open) {
            return Some(audience_closed());
        }
        let agreed = join.evidence.agreed.text()?;
        let is_known =
            |(of, text): &(AudienceId, ConsentText)| *of == join.audience && text.id == agreed;
        let is_known = self.texts.iter().any(is_known);
        (!is_known).then(unknown_consent_text)
    }
}

#[async_trait]
impl SubscriberSignup for FakeSubscribers {
    async fn texts(
        &self,
        call: &Call,
        asked: AskConsentTexts,
    ) -> Answer<Result<Vec<ConsentText>, Problem>> {
        let workspace = call.scope()?.workspace();
        let state = self.state();
        if !state.has(workspace, asked.project, asked.audience) {
            return Ok(Err(audience_not_found()));
        }
        Ok(Ok(state.newest_texts(asked.audience)))
    }

    async fn join(
        &self,
        call: &Call,
        transaction: &dyn Transaction,
        join: Join,
    ) -> Answer<Result<(), Problem>> {
        let workspace = call.scope()?.workspace();
        let length = join.key.chars().count();
        if !(1..=SIGNUP_KEY_LENGTH).contains(&length) {
            let log = format!("a key of {length} characters");
            return Err(CallError::permanent("bad_key", log));
        }
        let mut state = self.state();
        if !state.has(workspace, join.project, join.audience) {
            return Ok(Err(audience_not_found()));
        }
        let mut taken = state.joined.iter();
        let known = taken.find(|(owner, one)| *owner == workspace && one.key == join.key);
        if let Some((_, known)) = known {
            let is_the_same = *known == join;
            return if is_the_same {
                Ok(Ok(()))
            } else {
                Err(signup_key_in_use(&join.key))
            };
        }
        if let Some(refusal) = state.refusal(&join) {
            return Ok(Err(refusal));
        }
        let key = join.key.clone();
        state.joined.push((workspace, join));
        let shared = Arc::clone(&self.state);
        FakeTransaction::on_undo(transaction, move || {
            let mut state = shared.lock().unwrap_or_else(PoisonError::into_inner);
            state
                .joined
                .retain(|(owner, one)| (*owner, &one.key) != (workspace, &key));
        });
        Ok(Ok(()))
    }
}
