// SPDX-License-Identifier: Apache-2.0
//! Why a page is a prospect, what a reading of it says, and how the reasons of one page are kept.

use ever_pinler_core::moment;
use serde::{Deserialize, Deserializer, Serialize};
use time::OffsetDateTime;
use utoipa::ToSchema;

use crate::tables::kinds::PageState;

/// Why a page is worth asking for a mention.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "kebab-case")]
#[schema(as = ProspectReasonKind)]
pub(crate) enum ReasonKind {
    /// Captured answers cite it.
    Cited,
    /// It names competitors and not the product. This follows the reading of a page found for another reason and never
    /// stands alone.
    LeavesYouOut,
    /// It links to a competitor and not to the product.
    LinkGap,
    /// It ranks for a keyword as a list, a comparison or a page of alternatives.
    RankingList,
    /// Somebody added it.
    Imported,
}

impl ReasonKind {
    pub(crate) const ALL: [Self; 5] = [
        Self::Cited,
        Self::LeavesYouOut,
        Self::LinkGap,
        Self::RankingList,
        Self::Imported,
    ];

    pub(crate) const fn as_str(self) -> &'static str {
        match self {
            Self::Cited => "cited",
            Self::LeavesYouOut => "leaves-you-out",
            Self::LinkGap => "link-gap",
            Self::RankingList => "ranking-list",
            Self::Imported => "imported",
        }
    }
}

/// One reason a page was found for, as it is kept and as people see it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
#[schema(as = ProspectReason)]
pub(crate) struct Reason {
    pub(crate) kind: ReasonKind,
    pub(crate) detail: String,
    /// The run the reason comes from. Null for an import.
    #[schema(value_type = Option<Uuid>, required = true)]
    pub(crate) run_id: Option<String>,
    /// The observation in that run.
    #[schema(minimum = 0, required = true)]
    pub(crate) observation: Option<u32>,
    /// What a ranking or link gap reason is about: the keyword searched or the competitor linked. A page keeps one such
    /// reason per subject, from the newest run. Absent on other reasons.
    #[serde(
        default,
        deserialize_with = "given",
        skip_serializing_if = "Option::is_none"
    )]
    #[schema(value_type = Option<String>)]
    #[expect(
        clippy::option_option,
        reason = "a missing subject and a subject that is null mean two things"
    )]
    pub(crate) subject: Option<Option<String>>,
}

/// A member that is there, with null apart from a missing one: a ranking whose keyword is not known has null.
#[expect(
    clippy::option_option,
    reason = "a missing subject and a subject that is null mean two things"
)]
fn given<'de, D: Deserializer<'de>>(value: D) -> Result<Option<Option<String>>, D::Error> {
    Option::deserialize(value).map(Some)
}

/// What a reading of a prospect's page found, as it is kept and as people see it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
#[schema(as = ProspectReading)]
pub(crate) struct Reading {
    pub(crate) state: PageState,
    pub(crate) links_product: bool,
    pub(crate) mentions_product: bool,
    pub(crate) competitors_linked: Vec<String>,
    pub(crate) competitors_mentioned: Vec<String>,
    /// The page's language code from its html element.
    #[schema(required = true)]
    pub(crate) language: Option<String>,
    #[serde(with = "moment")]
    #[schema(value_type = String, format = DateTime)]
    pub(crate) checked_at: OffsetDateTime,
}

impl Reason {
    /// Whether it holds words from outside: of an answer that cites the page, or of the note it was added with. Pinler
    /// writes the others itself, and the one that only counts the answers of a run.
    pub(crate) const fn is_in_words_from_outside(&self) -> bool {
        matches!(self.kind, ReasonKind::Cited | ReasonKind::Imported) && self.run_id.is_none()
    }

    /// What makes two reasons the same finding.
    fn is_same_finding(&self, other: &Self) -> bool {
        if self.kind != other.kind || self.run_id.is_some() != other.run_id.is_some() {
            return false;
        }
        match self.run_id {
            Some(_) => self.run_id == other.run_id && self.observation == other.observation,
            None => self.detail == other.detail,
        }
    }

    /// Reasons kept before they carried a subject name it in their detail: the keyword in quotes, or the competitor
    /// after "Links to".
    fn names_subject(&self, subject: &str) -> bool {
        if self.kind == ReasonKind::RankingList {
            return self.detail.contains(&format!("\"{subject}\""));
        }
        let after = self.detail.strip_prefix("Links to ");
        let after = after.and_then(|after| after.strip_prefix(subject));
        after.is_some_and(|after| after.starts_with(" (") || after.starts_with(','))
    }

    /// Whether a newer reason takes the place of this one: a page has one standing for being cited, one for each keyword
    /// it ranks for and one for each competitor it links.
    fn gives_way_to(&self, newer: &Self) -> bool {
        if self.kind != newer.kind {
            return false;
        }
        if newer.kind == ReasonKind::Cited {
            return true;
        }
        match (&self.subject, &newer.subject) {
            (_, None) | (None, Some(None)) => false,
            (Some(kept), Some(newer)) => kept == newer,
            (None, Some(Some(newer))) => self.names_subject(newer),
        }
    }
}

/// Puts a reason in the place of the first one that gives way to it, and drops the others that do.
fn replace_standing(reasons: &mut Vec<Reason>, reason: &Reason) -> bool {
    let place = reasons.iter().position(|kept| kept.gives_way_to(reason));
    let Some(place) = place else {
        return false;
    };
    let mut position = 0;
    reasons.retain(|kept| {
        let stays = position <= place || !kept.gives_way_to(reason);
        position += 1;
        stays
    });
    reasons[place] = reason.clone();
    true
}

/// The reasons of a page with new ones: those it has stay in their order, a newer one takes the place of the one before
/// it, and no finding is there twice.
pub(crate) fn merge_reasons(kept: &[Reason], incoming: &[Reason]) -> Vec<Reason> {
    let mut merged = kept.to_vec();
    // A finding that gave way to a newer one is still known, so an old run cannot bring it back in the same round.
    let mut known = kept.to_vec();
    for reason in incoming {
        if replace_standing(&mut merged, reason) {
            continue;
        }
        if known.iter().any(|one| one.is_same_finding(reason)) {
            continue;
        }
        known.push(reason.clone());
        merged.push(reason.clone());
    }
    merged
}

/// The reasons of a page with those of an older run. A search meets the newest runs first, so an older one adds only a
/// standing the page does not have yet.
pub(crate) fn add_older_reasons(kept: Vec<Reason>, older: &[Reason]) -> Vec<Reason> {
    let mut merged = kept;
    for reason in older {
        if !merged.iter().any(|one| one.gives_way_to(reason)) {
            merged = merge_reasons(&merged, std::slice::from_ref(reason));
        }
    }
    merged
}

/// What a page that names competitors and not the product is told by, or nothing for any other page.
pub(crate) fn leaves_you_out(reading: Option<&Reading>) -> Option<String> {
    let reading = reading.filter(|reading| reading.state == PageState::Found)?;
    if reading.links_product || reading.mentions_product {
        return None;
    }
    let mut named: Vec<&str> = Vec::new();
    let sites = reading.competitors_linked.iter();
    for site in sites.chain(&reading.competitors_mentioned) {
        if !named.contains(&site.as_str()) {
            named.push(site);
        }
    }
    if named.is_empty() {
        return None;
    }
    Some(format!("Names {}, not your product", named.join(", ")))
}

/// The reasons of a page after a reading. "Leaves you out" follows the newest reading, so a page that names the product
/// since is not kept for it.
pub(crate) fn reading_reasons(reasons: Vec<Reason>, reading: Option<&Reading>) -> Vec<Reason> {
    let mut kept = reasons;
    kept.retain(|reason| reason.kind != ReasonKind::LeavesYouOut);
    if let Some(detail) = leaves_you_out(reading) {
        kept.push(Reason {
            kind: ReasonKind::LeavesYouOut,
            detail,
            run_id: None,
            observation: None,
            subject: None,
        });
    }
    kept
}

/// The later of two readings. The reading of a cited page knows no language, so a newer one keeps the language the
/// reading before it found.
pub(crate) fn newer(kept: Option<Reading>, incoming: Option<Reading>) -> Option<Reading> {
    let (kept, incoming) = match (kept, incoming) {
        (Some(kept), Some(incoming)) => (kept, incoming),
        (kept, incoming) => return incoming.or(kept),
    };
    if incoming.checked_at <= kept.checked_at {
        return Some(kept);
    }
    let language = incoming.language.or(kept.language);
    Some(Reading {
        language,
        ..incoming
    })
}

/// The reasons that the targeting keeps.
pub(crate) fn targeted_reasons(reasons: Vec<Reason>, left_out: &[ReasonKind]) -> Vec<Reason> {
    let mut kept = reasons;
    kept.retain(|reason| !left_out.contains(&reason.kind));
    kept
}

/// Whether the targeting leaves a page out. "Leaves you out" follows a reading of a page found for another reason, so it
/// never keeps one that is left out for every other.
pub(crate) fn left_out_by_targeting(reasons: &[Reason], left_out: &[ReasonKind]) -> bool {
    let found = reasons.iter();
    let mut found = found.filter(|reason| reason.kind != ReasonKind::LeavesYouOut);
    found.all(|reason| left_out.contains(&reason.kind))
}
