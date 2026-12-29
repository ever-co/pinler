// SPDX-License-Identifier: Apache-2.0
//! A single paid page at a time. Two independent bookmarks let fresh posts and replies
//! keep coming in while a first import is still paging through older activity.
use ever_pinler_db::DbErr;
use ever_pinler_social_source_api::{Kind, Network, Reading};
use serde::{Deserialize, Serialize};
use std::collections::VecDeque;
use time::{Date, Duration, OffsetDateTime};

use super::tables::profile;

const HISTORY: u32 = 500_000;
const REPLY_HISTORY: u32 = 100_000;
const MAX_RECENT_PAGES: u8 = 10;

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
struct Bookmark {
    spent: u32,
    cursor: Option<String>,
    newest: Option<i64>,
    through: Option<i64>,
    since: Option<i64>,
    complete: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub(super) struct Page {
    pub(super) kind: Kind,
    pub(super) cursor: Option<String>,
    before: Option<i64>,
    number: u8,
    history: bool,
}

impl Page {
    fn first(kind: Kind, before: Option<i64>) -> Self {
        Self {
            kind,
            cursor: None,
            before,
            number: 1,
            history: false,
        }
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub(super) struct Progress {
    posts: Bookmark,
    replies: Bookmark,
    queue: VecDeque<Page>,
    pub(super) flight: Option<String>,
    pub(super) retries: u8,
}

impl Progress {
    pub(super) fn load(a: &profile::Model) -> Result<Self, DbErr> {
        if a.progress.is_null() {
            return Ok(Self::default());
        }
        serde_json::from_value(a.progress.clone())
            .map_err(|_| DbErr::Custom("Unknown social collection state.".into()))
    }

    pub(super) fn save(&self, a: &mut profile::Model) -> Result<(), DbErr> {
        a.progress = serde_json::to_value(self).map_err(|e| DbErr::Custom(e.to_string()))?;
        Ok(())
    }

    pub(super) fn begin(&mut self, n: Network) {
        self.flight = None;
        self.retries = 0;
        self.queue.clear();
        self.queue
            .push_back(Page::first(Kind::Profile, self.posts.newest));
        if n != Network::Instagram {
            self.queue
                .push_back(Page::first(Kind::Posts, self.posts.newest));
        }
        if n == Network::X {
            self.queue
                .push_back(Page::first(Kind::Replies, self.replies.newest));
        }
    }

    pub(super) fn has_work(&self) -> bool {
        !self.queue.is_empty()
    }

    fn bookmark(&mut self, kind: Kind) -> &mut Bookmark {
        if kind == Kind::Replies {
            &mut self.replies
        } else {
            &mut self.posts
        }
    }

    pub(super) fn take(&mut self, n: Network) -> Option<Page> {
        while let Some(page) = self.queue.pop_front() {
            if page.history {
                let cap = if page.kind == Kind::Replies {
                    REPLY_HISTORY
                } else {
                    HISTORY
                };
                let mark = self.bookmark(page.kind);
                let cost = n.micros(page.kind);
                if mark.spent + cost > cap {
                    continue;
                }
                mark.spent += cost;
            }
            return Some(page);
        }
        None
    }

    pub(super) fn retry(&mut self, page: Page) -> Duration {
        self.queue.push_front(page);
        self.retries += 1;
        Duration::minutes(1_i64 << self.retries)
    }

    pub(super) fn received(
        &mut self,
        n: Network,
        page: &Page,
        answer: &Reading,
        now: OffsetDateTime,
    ) {
        self.retries = 0;
        if page.kind == Kind::Profile {
            // Only Instagram embeds posts. A profile can have followers but no preview,
            // which is different from the source explicitly reporting zero posts.
            let missing_preview = answer.posts.is_empty()
                && answer.next.is_none()
                && answer.profile.as_ref().and_then(|p| p.post_count) != Some(0);
            if n != Network::Instagram || missing_preview {
                return;
            }
        }
        let kind = if page.kind == Kind::Replies {
            Kind::Replies
        } else {
            Kind::Posts
        };
        let times = answer
            .posts
            .iter()
            .map(|one| one.published)
            .chain(answer.replies.iter().map(|one| one.published))
            .filter(|t| *t <= now)
            .map(OffsetDateTime::unix_timestamp);
        let latest = times.clone().max();
        // A pinned item before the newest post says nothing about the dates covered
        // by the feed. Keep the item, but page through the chronological part.
        let oldest = times.skip_while(|t| Some(*t) != latest).min();
        let cutoff = (now - Duration::days(90)).unix_timestamp();
        let mark = self.bookmark(kind);
        mark.newest = mark.newest.max(latest);
        mark.through = Some(now.unix_timestamp());
        let next = answer
            .next
            .clone()
            .filter(|v| !v.is_empty() && v.len() <= 8192 && page.cursor.as_ref() != Some(v));
        let reached = latest.is_some_and(|t| t <= cutoff) || next.is_none();
        let recent = page.before.is_some() && !page.history;
        if recent
            && !reached
            && oldest.is_none_or(|t| Some(t) > page.before)
            && page.number < MAX_RECENT_PAGES
        {
            self.queue.push_back(Page {
                kind,
                cursor: next,
                number: page.number + 1,
                ..page.clone()
            });
            return;
        }
        if !recent || reached || mark.cursor.is_none() {
            if reached {
                mark.complete = true;
                // A new 90-day window must not forget days already read for comparisons.
                mark.since = Some(mark.since.unwrap_or(cutoff).min(cutoff));
                mark.cursor = None;
            } else if !mark.complete {
                mark.cursor = next;
                if let Some(t) = oldest {
                    let start = t.max(cutoff);
                    mark.since = Some(mark.since.unwrap_or(start).min(start));
                }
            }
        }
        if let Some(cursor) = mark.cursor.clone() {
            self.queue.push_back(Page {
                kind,
                cursor: Some(cursor),
                number: 1,
                history: true,
                before: None,
            });
        }
    }

    pub(super) fn covers(&self, kind: Kind, first: Date, last: Date) -> bool {
        let feed = if kind == Kind::Replies {
            &self.replies
        } else {
            &self.posts
        };
        let day = |epoch| {
            OffsetDateTime::from_unix_timestamp(epoch)
                .ok()
                .map(OffsetDateTime::date)
        };
        let through = feed.through.and_then(day);
        let since = feed.since.and_then(day).or(through);
        since.is_some_and(|s| s <= first) && through.is_some_and(|e| e >= last)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ever_pinler_social_source_api::{Post, Profile};
    use ever_pinler_test_utils::TEST_NOW;

    fn answer(cursor: &str) -> Reading {
        Reading {
            posts: vec![
                Post {
                    published: TEST_NOW - Duration::days(120),
                    ..Post::default()
                },
                Post {
                    published: TEST_NOW - Duration::DAY,
                    ..Post::default()
                },
            ],
            next: Some(cursor.into()),
            ..Reading::default()
        }
    }

    #[test]
    fn a_profile_without_an_instagram_preview_does_not_measure_a_quiet_period() {
        let mut work = Progress::default();
        let page = Page::first(Kind::Profile, None);
        let reading = |post_count| Reading {
            profile: Some(Profile {
                followers: Some(12),
                post_count,
                ..Profile::default()
            }),
            ..Reading::default()
        };
        let day = TEST_NOW.date();
        for count in [None, Some(12)] {
            work.received(Network::Instagram, &page, &reading(count), TEST_NOW);
            assert!(!work.covers(Kind::Posts, day, day));
        }
        work.received(Network::Instagram, &page, &reading(Some(0)), TEST_NOW);
        assert!(work.covers(Kind::Posts, day - Duration::days(89), day));
    }

    #[test]
    fn refreshing_an_empty_feed_preserves_earlier_measured_days() {
        let mut work = Progress::default();
        let page = Page::first(Kind::Posts, None);
        let next = TEST_NOW + Duration::days(2);
        for when in [TEST_NOW, next] {
            work.received(Network::X, &page, &Reading::default(), when);
        }
        let first = TEST_NOW.date() - Duration::days(89);
        assert!(work.covers(Kind::Posts, first, next.date()));
    }

    #[test]
    fn history_continues_after_a_pinned_post_and_after_a_day_with_no_credit() {
        let n = Network::Instagram;
        let mut work = Progress::default();
        work.begin(n);
        let first = work.take(n).expect("profile");
        work.received(n, &first, &answer("older"), TEST_NOW);
        assert_eq!(
            work.posts.since,
            Some((TEST_NOW - Duration::DAY).unix_timestamp())
        );
        work.begin(n);
        let today = work.take(n).expect("a new profile read");
        let mut fresh = answer("recent");
        fresh.posts[1].published = TEST_NOW;
        work.received(n, &today, &fresh, TEST_NOW + Duration::DAY);
        let recent = work.take(n).expect("new posts after the pinned item");
        assert_eq!(recent.cursor.as_deref(), Some("recent"));
        work.received(n, &recent, &answer("more"), TEST_NOW + Duration::DAY);
        let older = work.take(n).expect("the saved bookmark");
        assert_eq!(older.kind, Kind::Posts);
        assert_eq!(older.cursor.as_deref(), Some("older"));
        let last = Reading {
            posts: vec![Post {
                published: TEST_NOW - Duration::days(95),
                ..Post::default()
            }],
            next: Some("too-old".into()),
            ..Reading::default()
        };
        work.received(n, &older, &last, TEST_NOW + Duration::DAY);
        assert!(!work.has_work());
    }

    #[test]
    fn posts_and_replies_draw_from_different_history_limits() {
        let mut work = Progress::default();
        for kind in [Kind::Posts, Kind::Replies] {
            let maximum = if kind == Kind::Replies {
                REPLY_HISTORY
            } else {
                HISTORY
            };
            let cost = Network::X.micros(kind);
            work.bookmark(kind).spent = maximum - cost;
            let page = Page {
                history: true,
                ..Page::first(kind, None)
            };
            work.queue.extend([page.clone(), page]);
            assert!(work.take(Network::X).is_some());
            assert!(work.take(Network::X).is_none());
            assert_eq!(work.bookmark(kind).spent, maximum);
        }
    }
}
