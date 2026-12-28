// SPDX-License-Identifier: Apache-2.0
//! A form on a site, or a route a site offers to agents. Pinler never fills in a form and never calls such a route: a
//! person does, or their own agent. What Pinler looks after is the page the site then shows.

use ever_pinler_core::async_trait;
use ever_pinler_core::contract::{Answer, Call, Nothing};
use ever_pinler_destination_api::{
    CheckAsked, DestinationMethod, DestinationPages, Handoff, HandoffAsked, Hearing, ListingPage,
    Method, PageAsked, PageState, Pause, Receipt, ReceiptAsked, Refused, SendAsked, Serves,
    Standing, Stands, Step, TargetAsked, TargetRead, step,
};

use super::{NO_LISTING, NOT_FOLLOWED, by_hand};
use crate::handoff::{agent_steps, manual_link, receipt_for};

const NO_SITE: &str = "This destination has no site to read the listing from.";
const NO_PRODUCT: &str = "This submission names no product to look for.";
const PAGE_UNREADABLE: &str = "Pinler could not read the listing page. It tries again later.";
const PAGE_MISSING: &str = "The listing page does not exist yet.";
const BY_HAND: &str = "A form is sent by a person. Send this entry from your agent or by hand.";

/// The way in of a form or a route for agents.
#[derive(Debug, Clone, Copy, Default)]
pub struct FormMethod;

/// Where the listing page leaves the entry. A page that could not be read or does not name the product says nothing of
/// the entry yet.
fn standing(asked: &CheckAsked) -> Result<Standing, Pause> {
    let nothing = |note: &str| Ok(Standing::at(Stands::NotFollowed).note(note));
    if asked.receipt.kind != "listing" {
        return nothing(NOT_FOLLOWED);
    }
    let url = asked.receipt.url.as_str();
    if url.is_empty() {
        return nothing(NO_LISTING);
    }
    let Some(site) = &asked.site else {
        return nothing(NO_SITE);
    };
    let Some(product) = &asked.product else {
        return nothing(NO_PRODUCT);
    };
    let wanted = PageAsked {
        url: url.to_owned(),
        site: site.clone(),
        terms: product.terms.clone(),
        addresses: product.addresses.clone(),
    };
    let mut hearing = Hearing::of(&asked.heard);
    let page: ListingPage = hearing.call::<dyn DestinationPages, _, _>("read", &wanted)?;
    let read = |standing: Standing| Standing {
        link: page.link.clone(),
        indexable: page.indexable,
        ..standing.url(url)
    };
    Ok(match page.state {
        PageState::Unreadable => Standing::at(Stands::Unknown).note(PAGE_UNREADABLE),
        PageState::Gone => {
            let missing = Standing::at(Stands::Missing).reason("missing");
            read(missing.note(PAGE_MISSING))
        }
        PageState::Found if !page.mentions => {
            let sentence = format!("The listing page does not mention {}.", product.name);
            Standing::at(Stands::Unknown).note(sentence)
        }
        PageState::Found => read(Standing::at(Stands::Listed).reason("shown")),
    })
}

#[async_trait]
impl DestinationMethod for FormMethod {
    async fn describe(&self, _: &Call, _: Nothing) -> Answer<Serves> {
        Ok(Serves {
            serves: vec![Method::WebForm, Method::AgentApi],
            sends: Vec::new(),
        })
    }

    /// A form shows nothing before it is sent. What the site's own search says is read apart from it.
    async fn read_target(&self, _: &Call, _: TargetAsked) -> Answer<Step<TargetRead>> {
        Ok(Step::Done(TargetRead::default()))
    }

    async fn receipt(&self, _: &Call, asked: ReceiptAsked) -> Answer<Result<Receipt, Refused>> {
        let receipt = receipt_for(&asked.change, &asked.url, asked.site.as_deref());
        Ok(receipt.map_err(|sentence| Refused { sentence }))
    }

    async fn handoff(&self, _: &Call, asked: HandoffAsked) -> Answer<Handoff> {
        Ok(Handoff {
            steps: agent_steps(&asked.change),
            link: manual_link(&asked.change),
        })
    }

    async fn find_sent(&self, _: &Call, _: SendAsked) -> Answer<Step<Option<Receipt>>> {
        Ok(Step::Done(None))
    }

    async fn send(&self, _: &Call, _: SendAsked) -> Answer<Step<Receipt>> {
        Err(by_hand(BY_HAND))
    }

    async fn check(&self, _: &Call, asked: CheckAsked) -> Answer<Step<Standing>> {
        step(standing(&asked))
    }
}
