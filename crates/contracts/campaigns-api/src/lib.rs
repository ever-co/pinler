// SPDX-License-Identifier: Apache-2.0
//! What other modules ask the module `campaigns`, and what they declare for it.
//!
//! A campaign holds one goal, the people it is for, a plan, one yes, a budget and a result. Everything that goes out is a
//! record of the module that does it: an article, an e-mail, a plan of submissions. A module that has such records declares
//! each kind with a [`CampaignPart`] and answers what the plan needs. One that counts something a campaign can have as its
//! goal declares a [`CampaignFigure`]. The module `campaigns` names none of them, so a new channel changes nothing there.
//!
//! The other way round there is [`CampaignActivities`]: a module puts a record of its own into a campaign, tells how it
//! goes, and asks whether something that costs money may begin.
//!
//! With the feature `testing` there is a fake in memory.

mod activities;
mod event;
mod figure;
mod part;
mod refusals;
#[cfg(feature = "testing")]
pub mod testing;

pub use activities::{
    AskPlaces, AttachRecord, CampaignActivities, CampaignPlace, DetachRecord, KEY_LENGTH,
    MAX_PLACES, MaySpend, News, SpendPlaceId, Spent, TellRow, WORDS_LENGTH,
};
pub use event::{
    AboutCampaign, CampaignBudgetRaised, CampaignEnd, CampaignFinished, CampaignPaused,
    CampaignStarted, CampaignStopped,
};
pub use figure::{CampaignFigure, FigureUnit, ReadFigure};
pub use part::{
    Asks, CampaignId, CampaignPart, CampaignRowId, ChangeRow, CopyRow, MAX_OFFERED, MAX_READ,
    MakeRow, MakesOne, Offer, OfferRows, PartAsked, PartRow, PartSaid, PlanProof, PlanRow,
    ReadRows, RowCount, RowDays, RowStands, ShowRow, ShownPart, ShownText, StartRow, Told,
};
pub use refusals::{campaign_not_found, in_another_campaign, nothing_left, row_is_held};
