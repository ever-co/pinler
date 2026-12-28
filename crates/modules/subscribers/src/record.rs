// SPDX-License-Identifier: Apache-2.0
//! The record of consents: who said what, when and where.
//!
//! A row of it is never changed. What could tell who somebody is stands beside it, in the details, and goes when they are
//! erased. The row stays then: that somebody said yes to this text at that moment.

use std::collections::BTreeMap;

use ever_pinler_approvals_api::PersonMark;
use ever_pinler_core::actor::Actor;
use ever_pinler_core::contract::CallError;
use ever_pinler_core::id::ContactId;
use ever_pinler_link_marks::names_person;
use ever_pinler_subscribers_api::Visit;
use sea_orm::ActiveValue::Set;
use sea_orm::entity::prelude::*;
use serde_json::Map;
use time::OffsetDateTime;
use url::Url;

use crate::tables::kinds::{ConsentKind, Method};
use crate::tables::{audience, consent_detail, consent_event, membership};
use crate::work::{Halt, Work, kept};

const AGENT_LENGTH: usize = 512;
const PATH_LENGTH: usize = 500;
const HOST_LENGTH: usize = 253;
pub(crate) const REASON_LENGTH: usize = 1000;
/// How many marks are kept. A link has five.
const MOST_MARKS: usize = 10;
const MARK_LENGTH: usize = 60;

/// Somebody said something, for one audience.
#[derive(Debug)]
pub(crate) struct Said<'a> {
    pub(crate) kind: ConsentKind,
    pub(crate) contact: ContactId,
    /// Their membership as it is after it.
    pub(crate) member: Option<&'a membership::Model>,
    pub(crate) method: Method,
    pub(crate) at: OffsetDateTime,
    pub(crate) actor: &'a Actor,
}

/// What is known of the visit they said it in.
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct Traces {
    pub(crate) visit: Visit,
    /// The marks of the link that led them there, by their name.
    pub(crate) marks: BTreeMap<String, String>,
    /// The host of the page before.
    pub(crate) came_from: Option<String>,
    /// Two capital letters.
    pub(crate) country: Option<String>,
    /// What they wrote and the project knows otherwise.
    pub(crate) submitted: BTreeMap<String, String>,
    /// Why, in their own words.
    pub(crate) reason: Option<String>,
}

/// A row of the record with what every one of them says. A sign-up adds to it what they agreed to.
pub(crate) fn row(
    work: &Work<'_>,
    audience: &audience::Model,
    said: &Said<'_>,
) -> Result<consent_event::ActiveModel, Halt> {
    let actor = serde_json::to_value(said.actor)
        .map_err(|error| CallError::permanent("bad_actor", error.to_string()))?;
    Ok(consent_event::ActiveModel {
        workspace_id: Set(work.workspace()),
        id: Set(work.cx.ids().next()),
        project_id: Set(audience.project_id),
        audience_id: Set(Some(audience.id)),
        membership_id: Set(said.member.map(|member| member.id)),
        person: Set(PersonMark::of(said.contact).uuid()),
        kind: Set(said.kind),
        at: Set(kept(said.at)),
        noted_at: Set(work.now()),
        state: Set(said.member.map(|member| member.state)),
        method: Set(Some(said.method)),
        actor: Set(actor),
        ..Default::default()
    })
}

/// Writes a row and what is known of the visit, and answers the id of the row. The row holds a mark, so the visit is told
/// whose it was.
pub(crate) async fn note(
    work: &Work<'_>,
    row: consent_event::ActiveModel,
    contact: ContactId,
    traces: &Traces,
) -> Result<Uuid, Halt> {
    let row = row.insert(work.txn.conn()).await?;
    if *traces != Traces::default() {
        let details = traces.row(work, row.id, contact);
        consent_detail::Entity::insert(details)
            .exec_without_returning(work.txn.conn())
            .await?;
    }
    Ok(row.id)
}

impl Traces {
    fn row(&self, work: &Work<'_>, event: Uuid, contact: ContactId) -> consent_detail::ActiveModel {
        let (page_host, page_path) = self.visit.page.as_deref().map_or_default(place_of);
        let agent = self.visit.user_agent.as_deref();
        let country = self.country.as_deref().filter(|text| is_country(text));
        consent_detail::ActiveModel {
            workspace_id: Set(work.workspace()),
            event_id: Set(event),
            contact_id: Set(contact.uuid()),
            ip: Set(self.visit.ip.map(|ip| ip.to_string())),
            user_agent: Set(agent.and_then(|text| words(text, AGENT_LENGTH))),
            page_host: Set(page_host),
            page_path: Set(page_path),
            came_from: Set(self.came_from.as_deref().and_then(host_of)),
            marks: Set(json_of(marks_of(&self.marks))),
            country: Set(country.map(str::to_owned)),
            submitted: Set(json_of(self.submitted.clone())),
            reason: Set(self
                .reason
                .as_deref()
                .and_then(|text| words(text, REASON_LENGTH))),
        }
    }
}

fn json_of(texts: BTreeMap<String, String>) -> Json {
    let texts = texts.into_iter().map(|(name, text)| (name, text.into()));
    Json::Object(texts.collect::<Map<String, Json>>())
}

/// A text without space around it, cut to its length. Nothing for an empty one, and no signs a database refuses.
pub(crate) fn words(text: &str, most: usize) -> Option<String> {
    let text: String = text
        .trim()
        .chars()
        .filter(|sign| *sign != '\0')
        .take(most)
        .collect();
    let text = text.trim_end();
    (!text.is_empty()).then(|| text.to_owned())
}

/// The host and the path of a page. What stands behind `?` or `#` can hold an address or a name, so it is never kept, and
/// neither is a path with an address in it.
fn place_of(page: &str) -> (Option<String>, Option<String>) {
    let Ok(page) = Url::parse(page.trim()) else {
        return (None, None);
    };
    let host = page.host_str().map(str::to_owned);
    let path = page.path();
    let holds_address = path.contains('@') || path.to_ascii_lowercase().contains("%40");
    let path = (host.is_some() && !holds_address).then(|| words(path, PATH_LENGTH));
    (host, path.flatten())
}

/// The site a page belongs to.
pub(crate) fn site_of(page: &str) -> Option<String> {
    place_of(page).0
}

/// The host of the page before, which may come as a whole address.
fn host_of(text: &str) -> Option<String> {
    let text = text.trim();
    let whole = if text.contains("://") {
        Url::parse(text)
    } else {
        Url::parse(&format!("https://{text}"))
    };
    let host = whole.ok()?.host_str()?.to_owned();
    (host.len() <= HOST_LENGTH).then_some(host)
}

/// The marks that say where a link stood. One that holds a person is left out.
fn marks_of(marks: &BTreeMap<String, String>) -> BTreeMap<String, String> {
    let is_name = |name: &str| {
        let is_sign = |sign: char| sign.is_ascii_alphanumeric() || sign == '_' || sign == '-';
        (1..=MARK_LENGTH).contains(&name.len()) && name.chars().all(is_sign)
    };
    let clean = marks.iter().filter_map(|(name, value)| {
        let value = words(value, MARK_LENGTH)?;
        let is_one = is_name(name) && !names_person(&value);
        is_one.then(|| (name.clone(), value))
    });
    clean.take(MOST_MARKS).collect()
}

fn is_country(text: &str) -> bool {
    text.len() == 2 && text.bytes().all(|byte| byte.is_ascii_uppercase())
}

#[cfg(test)]
mod tests;
