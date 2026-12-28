// SPDX-License-Identifier: Apache-2.0
//! The two suppliers behind `site.source@1`: the sites the sign-in of an account reads, and their figures day by day.
//!
//! A project takes its own property from the list, so only the sign-in of the account counts here, not the property the
//! account names for a run of research.

mod inspection;
mod properties;
mod search;
mod session;
mod visits;
mod words;

use ever_pinler_core::async_trait;
use ever_pinler_core::contract::{Answer, Call, Nothing};
use ever_pinler_plugin_api::host::HostHandle;
use ever_pinler_plugin_api::plugin::{Verified, not_offered};
use ever_pinler_site_source_api::{
    ACCOUNT_REFUSED, Day, InspectAsk, Inspection, InspectionRefused, SearchDayAsk, SearchDayPage,
    SearchTotal, SearchTotalsAsk, SiteSource, SourceDescription, SourceProperty, VisitDayAsk,
    VisitDayPage, checked_range, unknown_page_token,
};

pub use self::search::ROWS_PER_PAGE;
use self::session::Session;
pub use self::visits::VISITS_PER_PAGE;
use crate::Google;

/// How far back both suppliers are read: sixteen months, which is what Search Console keeps.
const KEEPS_DAYS: u32 = 480;
/// The start of a page token: the number of its first row.
const TOKEN: &str = "row:";

/// One of the two, with the sign-in of its handle.
pub(crate) struct GoogleSource {
    session: Session,
}

impl GoogleSource {
    pub(crate) const fn new(google: Google, host: HostHandle) -> Self {
        Self {
            session: Session::new(google, host),
        }
    }

    const fn google(&self) -> Google {
        self.session.google
    }

    /// Whether Google takes the sign-in, with how many properties it reads.
    pub(crate) async fn verify(&self) -> Answer<Verified> {
        let count = match self.google() {
            Google::SearchConsole => self.search_properties().await.map(|found| found.len()),
            Google::Analytics => self.summaries().await.map(|found| found.len()),
        };
        match count {
            Ok(count) => {
                let title = self.google().title();
                let note = format!("The sign-in reads {count} properties at {title}.");
                Ok(Verified::Works { note: Some(note) })
            }
            Err(error) if error.code == ACCOUNT_REFUSED => {
                let sentence = error.person.unwrap_or(error.log);
                Ok(Verified::Refused { sentence })
            }
            Err(error) => Err(error),
        }
    }
}

/// The row a page starts with.
fn start_of(token: Option<&str>) -> Answer<u64> {
    let Some(token) = token else {
        return Ok(0);
    };
    let row = token.strip_prefix(TOKEN).and_then(|row| row.parse().ok());
    row.ok_or_else(|| unknown_page_token(token))
}

/// The token of the page that starts with a row.
fn token_of(row: u64) -> String {
    format!("{TOKEN}{row}")
}

/// Whether a day is so long over that its figures stand, for a supplier that corrects the last `corrects` days.
fn is_over(day: Day, today: Day, corrects: u32) -> bool {
    day < today.minus(corrects.saturating_sub(1))
}

#[async_trait]
impl SiteSource for GoogleSource {
    async fn describe(&self, _: &Call, _: Nothing) -> Answer<SourceDescription> {
        Ok(match self.google() {
            Google::SearchConsole => search::description(),
            Google::Analytics => visits::description(),
        })
    }

    async fn properties(&self, _: &Call, _: Nothing) -> Answer<Vec<SourceProperty>> {
        match self.google() {
            Google::SearchConsole => self.search_properties().await,
            Google::Analytics => self.analytics_properties().await,
        }
    }

    async fn search_day(&self, _: &Call, ask: SearchDayAsk) -> Answer<SearchDayPage> {
        if self.google() == Google::Analytics {
            return Err(not_offered("search rows"));
        }
        self.search_rows(&ask).await
    }

    async fn search_totals(&self, _: &Call, ask: SearchTotalsAsk) -> Answer<Vec<SearchTotal>> {
        if self.google() == Google::Analytics {
            return Err(not_offered("search totals"));
        }
        checked_range(&ask)?;
        self.totals(&ask).await
    }

    async fn visit_day(&self, _: &Call, ask: VisitDayAsk) -> Answer<VisitDayPage> {
        if self.google() == Google::SearchConsole {
            return Err(not_offered("visits"));
        }
        self.visits(&ask).await
    }

    async fn inspect(
        &self,
        _: &Call,
        ask: InspectAsk,
    ) -> Answer<Result<Inspection, InspectionRefused>> {
        if self.google() == Google::Analytics {
            return Err(not_offered("inspections"));
        }
        self.inspection(&ask).await
    }

    async fn configured(&self, _: &Call, _: Nothing) -> Answer<bool> {
        Ok(self.session.is_connected())
    }
}

#[cfg(test)]
mod tests {
    use time::macros::date;

    use super::*;

    #[test]
    fn a_page_token_is_a_row_this_source_gave() {
        assert_eq!(start_of(None), Ok(0));
        assert_eq!(start_of(Some(&token_of(25_000))), Ok(25_000));
        for token in ["row:", "row:-1", "queries:20", "25000"] {
            let refused = start_of(Some(token)).expect_err("refused");
            assert_eq!(refused.code, "unknown_page_token", "{token}");
        }
    }

    #[test]
    fn the_last_days_may_still_change() {
        let today = Day(date!(2026 - 03 - 10));
        assert!(is_over(Day(date!(2026 - 03 - 07)), today, 3));
        assert!(!is_over(Day(date!(2026 - 03 - 08)), today, 3));
    }
}
