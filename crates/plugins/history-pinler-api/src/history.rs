// SPDX-License-Identifier: Apache-2.0
//! The answers of a project of the live app, oldest first, over its list of runs, which is newest first by place.
//!
//! A cursor names the last run a page read from, by its creation time and id, and how many of its answers were given.
//! A page finds the place of that run in the list with a few short questions, then reads the runs just newer, oldest
//! first. Runs added meanwhile move every place down; a page sees that in the run just older than those it read, and
//! looks for its place again. The list ends for now at a run that is still asked, so its answers come with the next
//! read.

use ever_pinler_answer_history_api::{
    AnswerHistory, HistoryCount, HistoryPage, LARGEST_PAGE, StoredAnswer, StoredAnswers,
    checked_limit,
};
use ever_pinler_core::async_trait;
use ever_pinler_core::contract::{Answer, Call, CallError};
use ever_pinler_plugin_api::host::HostHandle;
use time::OffsetDateTime;

use crate::answers::{answers_of, unfinished};
use crate::wire::{Account, Listed, Run, project_id, send};

/// Runs asked for at once when a page reads on.
const RUNS_AT_ONCE: u64 = 50;
/// How often a page looks for its place again when runs keep coming.
const PLACE_TRIES: u32 = 3;
/// Pages a count reads at most.
const COUNTED_PAGES: u32 = 10_000;

/// Where a page starts: a run and the answers of it already given.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Mark {
    created: i128,
    run: String,
    given: usize,
}

impl Mark {
    fn parse(cursor: &str) -> Answer<Self> {
        let unknown = || {
            CallError::permanent(
                "unknown_cursor",
                format!("not a cursor of this source: {cursor}"),
            )
        };
        let mut parts = cursor.split('~');
        let (Some(created), Some(run), Some(given), None) =
            (parts.next(), parts.next(), parts.next(), parts.next())
        else {
            return Err(unknown());
        };
        let created = created.parse().map_err(|_| unknown())?;
        let given = given.parse().map_err(|_| unknown())?;
        if !project_id(run) {
            return Err(unknown());
        }
        Ok(Self {
            created,
            run: run.to_owned(),
            given,
        })
    }

    fn cursor(&self) -> String {
        format!("{}~{}~{}", self.created, self.run, self.given)
    }

    fn of(run: &Run, given: usize) -> Self {
        Self {
            created: run.created_at.unix_timestamp_nanos(),
            run: run.id.clone(),
            given,
        }
    }

    /// Whether a run is this one or newer, in the order of the list.
    fn reaches(&self, run: &Run) -> bool {
        let key = (run.created_at.unix_timestamp_nanos(), run.id.as_str());
        key >= (self.created, self.run.as_str())
    }
}

/// Whether runs came in since the window was placed. A window placed by its mark ends just above the first run older
/// than the mark, or at the end of the list with no mark; a window that reads on ends just above the run read last.
fn moved(placed: bool, mark: Option<&Mark>, older: Option<&Run>) -> bool {
    if placed {
        return match (mark, older) {
            (None, Some(_)) => true,
            (Some(mark), Some(older)) => mark.reaches(older),
            (_, None) => false,
        };
    }
    match (mark, older) {
        (Some(mark), Some(older)) => older.id != mark.run,
        _ => true,
    }
}

/// The answers of the live app's runs.
pub struct PinlerHistory {
    host: HostHandle,
}

impl PinlerHistory {
    /// The source of this handle.
    #[must_use]
    pub fn new(host: HostHandle) -> Self {
        Self { host }
    }

    /// The runs at this place of the list, or none for a project the key does not reach.
    async fn runs(&self, project: &str, offset: u64, limit: u64) -> Answer<Option<Vec<Run>>> {
        let request = Account::of(&self.host)?.runs(project, offset, limit)?;
        match send(&self.host, request).await? {
            Listed::Runs(runs) => Ok(Some(runs)),
            Listed::UnknownProject => Ok(None),
        }
    }

    /// Whether the run at this place is the mark's or newer; with no mark, whether there is a run there.
    async fn reached(&self, project: &str, place: u64, mark: Option<&Mark>) -> Answer<bool> {
        let runs = self.runs(project, place, 1).await?.unwrap_or_default();
        Ok(runs
            .first()
            .is_some_and(|run| mark.is_none_or(|mark| mark.reaches(run))))
    }

    /// How many runs of the list are the mark's or newer, or all of them with no mark.
    async fn place_of(&self, project: &str, mark: Option<&Mark>) -> Answer<u64> {
        let mut low = 0;
        let mut high = 1;
        while self.reached(project, high - 1, mark).await? {
            low = high;
            high = high.saturating_mul(2);
        }
        while low + 1 < high {
            let middle = low + (high - low) / 2;
            if self.reached(project, middle - 1, mark).await? {
                low = middle;
            } else {
                high = middle;
            }
        }
        Ok(low)
    }

    /// One page from a mark, read by `list`.
    async fn page_from(
        &self,
        project: &str,
        from: Option<Mark>,
        limit: usize,
    ) -> Answer<StoredAnswers> {
        let mut answers: Vec<StoredAnswer> = Vec::new();
        let mut mark = from;
        let mut tries = 0;
        let mut newer = self.place_of(project, mark.as_ref()).await?;
        let mut placed = true;
        while newer > 0 {
            let take = newer.min(RUNS_AT_ONCE);
            let offset = newer - take;
            let Some(mut runs) = self.runs(project, offset, take + 1).await? else {
                return Ok(StoredAnswers {
                    answers,
                    next: None,
                });
            };
            let older = if runs.len() > usize::try_from(take).unwrap_or(usize::MAX) {
                runs.pop()
            } else {
                None
            };
            if moved(placed, mark.as_ref(), older.as_ref()) {
                tries += 1;
                if tries > PLACE_TRIES {
                    return Err(CallError::retry("source_moving", "runs keep coming in"));
                }
                newer = self.place_of(project, mark.as_ref()).await?;
                placed = true;
                continue;
            }
            for run in runs.iter().rev() {
                if unfinished(run, self.host.now()) {
                    return Ok(StoredAnswers {
                        answers,
                        next: None,
                    });
                }
                let skip = match &mark {
                    Some(mark) if mark.run == run.id => mark.given,
                    _ => 0,
                };
                let all = answers_of(run);
                for (number, answer) in all.into_iter().enumerate().skip(skip) {
                    if answers.len() == limit {
                        let next = Mark::of(run, number).cursor();
                        return Ok(StoredAnswers {
                            answers,
                            next: Some(next),
                        });
                    }
                    answers.push(answer);
                }
                mark = Some(Mark::of(run, usize::MAX));
            }
            newer = offset;
            placed = false;
        }
        Ok(StoredAnswers {
            answers,
            next: None,
        })
    }
}

#[async_trait]
impl AnswerHistory for PinlerHistory {
    async fn list(&self, _call: &Call, page: HistoryPage) -> Answer<StoredAnswers> {
        let limit = checked_limit(page.limit)?;
        let from = page.cursor.as_deref().map(Mark::parse).transpose()?;
        if !project_id(&page.project) {
            return Ok(StoredAnswers {
                answers: Vec::new(),
                next: None,
            });
        }
        self.page_from(&page.project, from, limit).await
    }

    async fn count(&self, call: &Call, count: HistoryCount) -> Answer<u64> {
        let since = count.since.unwrap_or(OffsetDateTime::UNIX_EPOCH);
        let mut counted: u64 = 0;
        let mut cursor = None;
        for _ in 0..COUNTED_PAGES {
            let page = HistoryPage {
                project: count.project.clone(),
                cursor,
                limit: LARGEST_PAGE,
            };
            let listed = self.list(call, page).await?;
            let later = listed
                .answers
                .iter()
                .filter(|one| one.asked_at >= since)
                .count();
            counted = counted.saturating_add(u64::try_from(later).unwrap_or(u64::MAX));
            let Some(next) = listed.next else {
                return Ok(counted);
            };
            cursor = Some(next);
        }
        Err(CallError::retry(
            "too_many_answers",
            "the count read its most pages",
        ))
    }
}
