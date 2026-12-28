// SPDX-License-Identifier: Apache-2.0
//! `campaigns` in memory, for the tests of a module whose records stand in a campaign.

use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use async_trait::async_trait;
use ever_pinler_core::contract::{Answer, Call, Nothing};
use ever_pinler_core::problem::Problem;
use ever_pinler_core::record::RecordRef;
use ever_pinler_core::transaction::Transaction;
use ever_pinler_test_utils::FakeTransaction;
use uuid::Uuid;

use crate::{
    AskPlaces, AttachRecord, CampaignActivities, CampaignId, CampaignPlace, CampaignRowId,
    DetachRecord, MaySpend, SpendPlaceId, Spent, TellRow, campaign_not_found, in_another_campaign,
    nothing_left, row_is_held,
};

/// A campaign the test knows.
#[derive(Debug, Clone)]
struct Known {
    id: CampaignId,
    name: String,
    /// What may be spent in it. Nothing for no limit.
    budget: Option<u64>,
    is_approved: bool,
}

/// Room somebody holds.
#[derive(Debug, Clone)]
struct Place {
    key: String,
    id: SpendPlaceId,
    campaign: Option<CampaignId>,
    micros: u64,
    is_known: bool,
}

#[derive(Debug, Clone, Default)]
struct State {
    campaigns: Vec<Known>,
    rows: Vec<(RecordRef, CampaignId, CampaignRowId)>,
    told: Vec<TellRow>,
    places: Vec<Place>,
    made: u128,
}

/// The campaigns without a database. A copy shares the same ones.
#[derive(Debug, Clone, Default)]
pub struct FakeCampaigns(Arc<Mutex<State>>);

impl FakeCampaigns {
    /// None yet.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// A draft with this name, and what it may spend.
    #[must_use]
    pub fn add(&self, name: &str, budget: Option<u64>) -> CampaignId {
        let mut state = self.state();
        let id = CampaignId(state.next());
        state.campaigns.push(Known {
            id,
            name: name.to_owned(),
            budget,
            is_approved: false,
        });
        id
    }

    /// Somebody says yes to it.
    pub fn approve(&self, campaign: CampaignId) {
        for one in &mut self.state().campaigns {
            one.is_approved |= one.id == campaign;
        }
    }

    /// Everything the modules told, the oldest first and each once.
    #[must_use]
    pub fn told(&self) -> Vec<TellRow> {
        self.state().told.clone()
    }

    /// What a campaign spent or holds room for, in millionths of a US dollar.
    #[must_use]
    pub fn spent_in(&self, campaign: CampaignId) -> u64 {
        self.state().spent_in(campaign)
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Changes the campaigns, and puts them back when the caller undoes its transaction.
    fn change<T>(&self, transaction: &dyn Transaction, change: impl FnOnce(&mut State) -> T) -> T {
        let mut state = self.state();
        let before = state.clone();
        let changed = change(&mut state);
        let shared = Arc::clone(&self.0);
        FakeTransaction::on_undo(transaction, move || {
            *shared.lock().unwrap_or_else(PoisonError::into_inner) = before;
        });
        changed
    }
}

impl State {
    const fn next(&mut self) -> Uuid {
        self.made += 1;
        Uuid::from_u128(0xCA00_0000 + self.made)
    }

    fn known(&self, campaign: CampaignId) -> Option<&Known> {
        self.campaigns.iter().find(|one| one.id == campaign)
    }

    fn of(&self, record: &RecordRef) -> Option<(CampaignRowId, &Known)> {
        let row = self.rows.iter().find(|(one, ..)| one == record)?;
        Some((row.2, self.known(row.1)?))
    }

    fn spent_in(&self, campaign: CampaignId) -> u64 {
        let places = self.places.iter();
        let own = places.filter(|place| place.campaign == Some(campaign));
        own.map(|place| place.micros).sum()
    }

    fn attach(&mut self, asked: AttachRecord) -> Result<CampaignRowId, Problem> {
        let known = self.known(asked.campaign).ok_or_else(campaign_not_found)?;
        if known.is_approved {
            return Err(row_is_held());
        }
        if let Some((row, holder)) = self.of(&asked.record) {
            if holder.id == asked.campaign {
                return Ok(row);
            }
            return Err(in_another_campaign(&holder.name, None));
        }
        let row = CampaignRowId(self.next());
        self.rows.push((asked.record, asked.campaign, row));
        Ok(row)
    }

    fn detach(&mut self, record: &RecordRef) -> Result<Nothing, Problem> {
        if self.of(record).is_some_and(|(_, known)| known.is_approved) {
            return Err(row_is_held());
        }
        self.rows.retain(|(one, ..)| one != record);
        Ok(Nothing {})
    }

    fn may_spend(&mut self, asked: MaySpend) -> Result<SpendPlaceId, Problem> {
        if let Some(place) = self.places.iter().find(|place| place.key == asked.key) {
            return Ok(place.id);
        }
        let campaign = self.of(&asked.record).map(|(_, known)| known.clone());
        if let Some(Known {
            id,
            budget: Some(budget),
            ..
        }) = &campaign
            && self.spent_in(*id).saturating_add(asked.most_micros) > *budget
        {
            return Err(nothing_left());
        }
        let id = SpendPlaceId(self.next());
        self.places.push(Place {
            key: asked.key,
            id,
            campaign: campaign.map(|known| known.id),
            micros: asked.most_micros,
            is_known: false,
        });
        Ok(id)
    }
}

#[async_trait]
impl CampaignActivities for FakeCampaigns {
    async fn attach(
        &self,
        _: &Call,
        transaction: &dyn Transaction,
        asked: AttachRecord,
    ) -> Answer<Result<CampaignRowId, Problem>> {
        Ok(self.change(transaction, |state| state.attach(asked)))
    }

    async fn detach(
        &self,
        _: &Call,
        transaction: &dyn Transaction,
        asked: DetachRecord,
    ) -> Answer<Result<Nothing, Problem>> {
        Ok(self.change(transaction, |state| state.detach(&asked.record)))
    }

    async fn places(&self, _: &Call, asked: AskPlaces) -> Answer<Vec<CampaignPlace>> {
        asked.check()?;
        let state = self.state();
        let place = |record: &RecordRef| {
            let (_, known) = state.of(record)?;
            Some(CampaignPlace {
                record: record.clone(),
                campaign: known.id,
                name: known.name.clone(),
                address: format!("/campaigns/{}/out", known.id),
                is_held: known.is_approved,
            })
        };
        Ok(asked.records.iter().filter_map(place).collect())
    }

    async fn tell(
        &self,
        _: &Call,
        transaction: &dyn Transaction,
        asked: TellRow,
    ) -> Answer<Nothing> {
        self.change(transaction, |state| {
            let is_news = |one: &TellRow| one.record == asked.record && one.news == asked.news;
            if state.of(&asked.record).is_some() && !state.told.iter().any(is_news) {
                state.told.push(asked);
            }
        });
        Ok(Nothing {})
    }

    async fn may_spend(
        &self,
        _: &Call,
        transaction: &dyn Transaction,
        asked: MaySpend,
    ) -> Answer<Result<SpendPlaceId, Problem>> {
        asked.check()?;
        Ok(self.change(transaction, |state| state.may_spend(asked)))
    }

    async fn spent(
        &self,
        _: &Call,
        transaction: &dyn Transaction,
        asked: Spent,
    ) -> Answer<Nothing> {
        self.change(transaction, |state| {
            let mut places = state.places.iter_mut();
            let place = places.find(|place| place.id == asked.place && !place.is_known);
            if let Some(place) = place {
                place.is_known = true;
                place.micros = asked.micros.unwrap_or(place.micros);
            }
        });
        Ok(Nothing {})
    }
}

#[cfg(test)]
mod tests {
    use ever_pinler_core::actor::Actor;
    use ever_pinler_core::name::{ModuleId, RecordKind};
    use ever_pinler_projects_api::ProjectId;
    use ever_pinler_test_utils::{TEST_NOW, call_in, two_workspaces};

    use super::*;
    use crate::News;

    fn article(number: u128) -> RecordRef {
        let module = ModuleId::from_static("content");
        RecordRef::new(
            module,
            RecordKind::from_static("article"),
            Uuid::from_u128(number),
        )
    }

    fn attach(campaign: CampaignId, record: RecordRef) -> AttachRecord {
        AttachRecord {
            project: ProjectId(Uuid::from_u128(1)),
            campaign,
            record,
            at: None,
            actor: Actor::LocalOwner,
        }
    }

    fn costs(key: &str, most_micros: u64) -> MaySpend {
        MaySpend {
            key: key.to_owned(),
            record: article(1),
            what: "A check".to_owned(),
            most_micros,
        }
    }

    #[tokio::test]
    async fn a_record_is_in_one_campaign_at_a_time() {
        let campaigns = FakeCampaigns::new();
        let (spring, winter) = (campaigns.add("Spring", None), campaigns.add("Winter", None));
        let (call, txn) = (call_in(&two_workspaces()[0]), FakeTransaction::begin());
        let row = campaigns
            .attach(&call, &txn, attach(spring, article(1)))
            .await;
        let row = row.expect("an answer").expect("a row");
        let again = campaigns
            .attach(&call, &txn, attach(spring, article(1)))
            .await;
        assert_eq!(again.expect("an answer").expect("the same row"), row);
        let taken = campaigns
            .attach(&call, &txn, attach(winter, article(1)))
            .await;
        let refused = taken
            .expect("an answer")
            .expect_err("it is in the other one");
        assert_eq!(refused.code, "in_another_campaign");
    }

    #[tokio::test]
    async fn the_same_said_twice_is_said_once() {
        let campaigns = FakeCampaigns::new();
        let spring = campaigns.add("Spring", None);
        let (call, txn) = (call_in(&two_workspaces()[0]), FakeTransaction::begin());
        let row = campaigns
            .attach(&call, &txn, attach(spring, article(1)))
            .await;
        row.expect("an answer").expect("a row");
        for record in [article(1), article(1), article(2)] {
            let news = TellRow {
                record,
                news: News::Done,
                at: TEST_NOW,
            };
            campaigns.tell(&call, &txn, news).await.expect("told");
        }
        assert_eq!(campaigns.told().len(), 1);
    }

    #[tokio::test]
    async fn a_budget_is_never_spent_twice() {
        let campaigns = FakeCampaigns::new();
        let spring = campaigns.add("Spring", Some(5));
        let (call, txn) = (call_in(&two_workspaces()[0]), FakeTransaction::begin());
        let row = campaigns
            .attach(&call, &txn, attach(spring, article(1)))
            .await;
        row.expect("an answer").expect("a row");
        let first = campaigns.may_spend(&call, &txn, costs("a", 4)).await;
        let first = first.expect("an answer").expect("there is room");
        let same = campaigns.may_spend(&call, &txn, costs("a", 4)).await;
        assert_eq!(same.expect("an answer").expect("the same place"), first);
        let more = campaigns.may_spend(&call, &txn, costs("b", 2)).await;
        let refused = more.expect("an answer").expect_err("no room");
        assert_eq!(refused.code, "budget_used_up");
        let spent = Spent {
            place: first,
            micros: Some(1),
        };
        campaigns.spent(&call, &txn, spent).await.expect("said");
        assert_eq!(campaigns.spent_in(spring), 1);
    }
}
