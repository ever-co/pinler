// SPDX-License-Identifier: Apache-2.0
//! The counts of a project's entries by stage, and the figures of the product's own site before the first entry went
//! out and now.

use ever_pinler_research_data_api::{SiteReading, SiteReadings};
use url::Url;

use crate::tables::kinds::State;

/// The states that close an entry.
pub(crate) const CLOSED: [State; 5] = [
    State::Declined,
    State::Failed,
    State::Skipped,
    State::Withdrawn,
    State::Removed,
];

/// How many entries are in each stage.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct Counts {
    pub(crate) prepared: u64,
    pub(crate) sending: u64,
    pub(crate) needs_you: u64,
    pub(crate) sent: u64,
    pub(crate) accepted: u64,
    pub(crate) listed: u64,
    pub(crate) closed: u64,
    pub(crate) open: u64,
}

/// The counts of the stages from the number of entries in each state.
pub(crate) fn counts(totals: &[(State, u64)]) -> Counts {
    let total = |states: &[State]| -> u64 {
        let wanted = totals.iter().filter(|(state, _)| states.contains(state));
        wanted.map(|(_, count)| count).sum()
    };
    let open = totals.iter().filter(|(state, _)| !CLOSED.contains(state));
    Counts {
        prepared: total(&[State::Draft, State::Approved]),
        sending: total(&[State::Sending, State::Uncertain]),
        needs_you: total(&[State::NeedsYou]),
        sent: total(&[State::Sent]),
        accepted: total(&[State::Accepted]),
        listed: total(&[State::Listed]),
        closed: total(&CLOSED),
        open: open.map(|(_, count)| count).sum(),
    }
}

/// The site an address or a bare host names: its host in lower case without `www.`. None for an address that cannot
/// be read; an address without a host gives an empty site, as before.
pub(crate) fn target_site(target: &str) -> Option<String> {
    let trimmed = target.trim();
    if trimmed.is_empty() {
        return None;
    }
    let address = if trimmed.contains("://") {
        trimmed.to_owned()
    } else {
        format!("https://{trimmed}")
    };
    let url = Url::parse(&address).ok()?;
    let host = url.host_str().unwrap_or_default().to_lowercase();
    let site = host.strip_prefix("www.").unwrap_or(&host);
    Some(site.to_owned())
}

/// The two figures of a site.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Figures {
    pub(crate) referring_domains: Option<SiteReading>,
    pub(crate) monthly_visits: Option<SiteReading>,
}

impl Figures {
    /// The figures of the site among the readings, none when the site has none.
    pub(crate) fn of(readings: Vec<SiteReadings>, site: &str) -> Self {
        let found = readings.into_iter().find(|readings| readings.site == site);
        found.map_or_else(Self::default, |readings| Self {
            referring_domains: readings.referring_domains,
            monthly_visits: readings.monthly_visits,
        })
    }
}

#[cfg(test)]
mod tests {
    use ever_pinler_golden_cases::{GoldenError, cases, check};
    use serde_json::Value;

    use super::{Counts, State, counts, target_site};

    #[test]
    fn a_target_names_its_site_as_before() -> Result<(), GoldenError> {
        check(cases!("research/target-site"), |(target,): (Value,)| {
            target
                .as_str()
                .and_then(target_site)
                .map_or(Value::Null, Value::String)
        })
    }

    #[test]
    fn the_stages_count_the_states_they_hold() {
        let totals = [
            (State::Draft, 2),
            (State::Approved, 1),
            (State::Uncertain, 1),
            (State::NeedsYou, 3),
            (State::Sent, 4),
            (State::Listed, 1),
            (State::Declined, 2),
            (State::Removed, 1),
        ];
        let expected = Counts {
            prepared: 3,
            sending: 1,
            needs_you: 3,
            sent: 4,
            accepted: 0,
            listed: 1,
            closed: 3,
            open: 12,
        };
        assert_eq!(counts(&totals), expected);
    }
}
