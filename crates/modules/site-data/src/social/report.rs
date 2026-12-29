// SPDX-License-Identifier: Apache-2.0
//! Observations are stored in UTC. A period includes today, with the preceding close as its growth baseline.
use std::collections::{BTreeMap, BTreeSet};

use ever_pinler_social_source_api::{Kind, Network};
use serde::Serialize;
use time::{Date, Duration, OffsetDateTime, format_description::well_known::Rfc3339};
use utoipa::ToSchema;
use uuid::Uuid;

use super::network;
use super::tables::{post, profile, reading};

#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct SocialReport {
    pub(super) from: String,
    pub(super) to: String,
    pub(super) connected: bool,
    pub(super) can_manage: bool,
    pub(super) daily_limit_micros: u32,
    /// Maximum cost reserved so far this UTC day, including calls with no confirmed answer.
    pub(super) reserved_micros: i64,
    pub(super) halted: bool,
    pub(super) networks: Vec<SocialNetwork>,
    pub(super) accounts: Vec<SocialAccount>,
    pub(super) brands: Vec<SocialGroup>,
    pub(super) platforms: Vec<SocialGroup>,
    pub(super) history: Vec<SocialDay>,
    pub(super) posts: Vec<SocialPost>,
    pub(super) activity: Vec<SocialActivity>,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct SocialNetwork {
    pub(super) network: String,
    pub(super) title: String,
    pub(super) daily_micros: u32,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct SocialMetrics {
    pub(super) followers: Option<i64>,
    pub(super) growth: Option<i64>,
    pub(super) posts: Option<u32>,
    pub(super) replies: Option<u32>,
    pub(super) views: Option<i64>,
    pub(super) likes: Option<i64>,
    pub(super) comments: Option<i64>,
    pub(super) shares: Option<i64>,
    pub(super) engagement: Option<f64>,
    pub(super) views_per_post: Option<f64>,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct SocialGroup {
    pub(super) label: String,
    pub(super) competitor: Option<String>,
    pub(super) metrics: SocialMetrics,
    pub(super) previous: SocialMetrics,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct SocialAccount {
    pub(super) id: Uuid,
    pub(super) network: String,
    pub(super) handle: String,
    pub(super) url: String,
    pub(super) name: Option<String>,
    pub(super) competitor: Option<String>,
    pub(super) paused: bool,
    pub(super) error: Option<String>,
    pub(super) last_attempt: Option<String>,
    pub(super) last_success: Option<String>,
    pub(super) metrics: SocialMetrics,
    pub(super) previous: SocialMetrics,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct SocialDay {
    pub(super) profile_id: Uuid,
    pub(super) day: String,
    pub(super) followers: Option<i64>,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct SocialActivity {
    pub(super) profile_id: Uuid,
    pub(super) day: String,
    pub(super) posts: Option<u32>,
    pub(super) replies: Option<u32>,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct SocialPost {
    pub(super) profile_id: Uuid,
    pub(super) id: String,
    pub(super) url: String,
    pub(super) text: String,
    pub(super) published: String,
    pub(super) views: Option<i64>,
    pub(super) likes: Option<i64>,
    pub(super) comments: Option<i64>,
    pub(super) shares: Option<i64>,
    pub(super) engagement: Option<f64>,
}

fn description(n: Network) -> SocialNetwork {
    let title = match n {
        Network::X => "X",
        Network::Instagram => "Instagram",
        Network::Tiktok => "TikTok",
        Network::Youtube => "YouTube",
        Network::Facebook => "Facebook",
        Network::Linkedin => "LinkedIn",
    };
    let mut daily = n.micros(Kind::Profile);
    if n != Network::Instagram {
        daily += n.micros(Kind::Posts);
    }
    if n == Network::X {
        daily += n.micros(Kind::Replies);
    }
    SocialNetwork {
        network: n.as_str().to_owned(),
        title: title.to_owned(),
        daily_micros: daily,
    }
}

fn timestamp(t: OffsetDateTime) -> String {
    t.format(&Rfc3339).unwrap_or_default()
}

fn sum(values: impl Iterator<Item = Option<i64>>) -> Option<i64> {
    values.flatten().reduce(i64::saturating_add)
}

#[allow(clippy::cast_precision_loss)] // Counts remain integers in storage. Ratios are approximate.
fn rate(p: &post::Model, followers: Option<i64>) -> Option<f64> {
    let total = sum([p.likes, p.comments, p.shares].into_iter())?;
    let base = followers.filter(|f| *f > 0)?;
    Some(100.0 * total as f64 / base as f64)
}

#[derive(Default)]
struct Totals {
    views: Option<i64>,
    likes: Option<i64>,
    comments: Option<i64>,
    shares: Option<i64>,
    engagement: f64,
    measured_engagement: u32,
    measured_views: u32,
    followers: Option<i64>,
    growth: Option<i64>,
    posts: Option<u32>,
    replies: Option<u32>,
}

fn add(target: &mut Option<i64>, value: Option<i64>) {
    if let Some(number) = value {
        *target = Some(target.unwrap_or(0).saturating_add(number));
    }
}

impl Totals {
    fn include(&mut self, p: &post::Model) {
        if p.reply {
            *self.replies.get_or_insert(0) += 1;
            return;
        }
        *self.posts.get_or_insert(0) += 1;
        add(&mut self.views, p.views);
        add(&mut self.likes, p.likes);
        add(&mut self.comments, p.comments);
        add(&mut self.shares, p.shares);
        self.measured_views += u32::from(p.views.is_some());
        if let Some(value) = rate(p, self.followers) {
            self.engagement += value;
            self.measured_engagement += 1;
        }
    }

    fn merge(&mut self, part: &Self) {
        if let Some(posts) = part.posts {
            *self.posts.get_or_insert(0) += posts;
        }
        add(&mut self.followers, part.followers);
        add(&mut self.growth, part.growth);
        if let Some(replies) = part.replies {
            *self.replies.get_or_insert(0) += replies;
        }
        add(&mut self.views, part.views);
        add(&mut self.likes, part.likes);
        add(&mut self.comments, part.comments);
        add(&mut self.shares, part.shares);
        self.measured_views += part.measured_views;
        self.engagement += part.engagement;
        self.measured_engagement += part.measured_engagement;
    }

    #[allow(clippy::cast_precision_loss)] // Only ratios are approximate.
    fn metrics(&self) -> SocialMetrics {
        SocialMetrics {
            followers: self.followers,
            growth: self.growth,
            posts: self.posts,
            replies: self.replies,
            views: self.views,
            likes: self.likes,
            comments: self.comments,
            shares: self.shares,
            engagement: (self.measured_engagement > 0)
                .then(|| self.engagement / f64::from(self.measured_engagement)),
            views_per_post: self
                .views
                .map(|v| v as f64 / f64::from(self.measured_views)),
        }
    }
}

#[derive(Default)]
struct Pair {
    current: Totals,
    previous: Totals,
}

impl Pair {
    fn add(&mut self, part: &Self) {
        self.current.merge(&part.current);
        self.previous.merge(&part.previous);
    }
    fn group(&self, label: String, competitor: Option<String>) -> SocialGroup {
        SocialGroup {
            label,
            competitor,
            metrics: self.current.metrics(),
            previous: self.previous.metrics(),
        }
    }
}

fn period(
    first: Date,
    end: Date,
    readings: &[&reading::Model],
    account: &profile::Model,
) -> Totals {
    let levels: Vec<_> = readings
        .iter()
        .filter(|r| r.day >= first - Duration::DAY && r.day <= end)
        .filter_map(|r| r.followers)
        .collect();
    let followers = readings
        .iter()
        .rev()
        .find(|r| r.day <= end && r.followers.is_some())
        .and_then(|r| r.followers);
    let growth = if levels.len() > 1 {
        levels
            .last()
            .zip(levels.first())
            .map(|(last, first)| last - first)
    } else {
        None
    };
    let progress = super::progress::Progress::load(account).unwrap_or_default();
    Totals {
        followers,
        growth,
        posts: progress.covers(Kind::Posts, first, end).then_some(0),
        replies: progress.covers(Kind::Replies, first, end).then_some(0),
        ..Totals::default()
    }
}

pub(super) struct Observations {
    pub(super) accounts: Vec<profile::Model>,
    pub(super) readings: Vec<reading::Model>,
    pub(super) posts: Vec<post::Model>,
    pub(super) today: Date,
    pub(super) length: Duration,
}

impl Observations {
    pub(super) fn report(
        mut self,
        project: &str,
        connected: bool,
        can_manage: bool,
        budget: &super::store::Allowance,
    ) -> SocialReport {
        let start = self.today - self.length + Duration::DAY;
        let mut brands = BTreeMap::<Option<String>, Pair>::new();
        let mut platforms = BTreeMap::<String, Pair>::new();
        let mut activity = BTreeMap::<(Date, Uuid), SocialActivity>::new();
        let mut result = SocialReport {
            from: start.to_string(),
            to: self.today.to_string(),
            connected,
            can_manage,
            daily_limit_micros: budget.cents * 10_000,
            reserved_micros: budget.reserved,
            halted: budget.halted,
            networks: Network::ALL.into_iter().map(description).collect(),
            accounts: vec![],
            brands: vec![],
            platforms: vec![],
            history: vec![],
            posts: vec![],
            activity: vec![],
        };
        self.readings.sort_by_key(|r| r.day);
        let mut days = BTreeMap::<Uuid, Vec<&reading::Model>>::new();
        for r in &self.readings {
            days.entry(r.profile_id).or_default().push(r);
        }
        let mut posts = BTreeMap::<Uuid, Vec<&post::Model>>::new();
        for p in &self.posts {
            posts.entry(p.profile_id).or_default().push(p);
        }
        for a in self.accounts {
            let Some(n) = network(&a.network) else {
                continue;
            };
            let readings = days.remove(&a.id).unwrap_or_default();
            let mut pair = Pair {
                current: period(start, self.today, &readings, &a),
                previous: period(start - self.length, start - Duration::DAY, &readings, &a),
            };
            pair.current.followers = pair.current.followers.or(a.followers);
            for r in readings
                .into_iter()
                .filter(|r| r.day >= start && r.day <= self.today)
            {
                result.history.push(SocialDay {
                    profile_id: a.id,
                    day: r.day.to_string(),
                    followers: r.followers,
                });
            }
            let rows = posts.remove(&a.id).unwrap_or_default();

            result.activity_of(&a, &mut pair, &rows, start, self.today, &mut activity);
            brands.entry(a.competitor.clone()).or_default().add(&pair);
            if a.competitor.is_none() {
                platforms.entry(a.network.clone()).or_default().add(&pair);
            }
            result.accounts.push(SocialAccount {
                id: a.id,
                network: a.network,
                url: n.url(&a.handle),
                handle: a.handle,
                name: a.name,
                competitor: a.competitor,
                paused: a.paused,
                error: a.error,
                last_attempt: a.last_attempt.map(timestamp),
                last_success: a.last_success.map(timestamp),
                metrics: pair.current.metrics(),
                previous: pair.previous.metrics(),
            });
        }
        result.brands = brands
            .into_iter()
            .map(|(brand, totals)| {
                totals.group(brand.clone().unwrap_or_else(|| project.to_owned()), brand)
            })
            .collect();
        result.platforms = platforms
            .into_iter()
            .map(|(name, totals)| totals.group(name, None))
            .collect();
        result.activity = activity.into_values().collect();
        result
            .posts
            .sort_by(|a, b| b.published.cmp(&a.published).then_with(|| b.id.cmp(&a.id)));
        result
    }
}

impl SocialReport {
    fn activity_of(
        &mut self,
        account: &profile::Model,
        pair: &mut Pair,
        rows: &[&post::Model],
        start: Date,
        end: Date,
        activity: &mut BTreeMap<(Date, Uuid), SocialActivity>,
    ) {
        let id = account.id;
        let length = end - start + Duration::DAY;
        if let Ok(progress) = super::progress::Progress::load(account) {
            for i in 0..length.whole_days() {
                let day = start + Duration::days(i);
                let posts = progress.covers(Kind::Posts, day, day).then_some(0);
                let replies = progress.covers(Kind::Replies, day, day).then_some(0);
                if posts.is_none() && replies.is_none() {
                    continue;
                }
                activity.insert(
                    (day, id),
                    SocialActivity {
                        profile_id: id,
                        day: day.to_string(),
                        posts,
                        replies,
                    },
                );
            }
        }
        let own: BTreeSet<_> = rows
            .iter()
            .filter(|p| !p.reply)
            .map(|p| &p.external_id)
            .collect();
        for p in rows {
            let day = p.published.date();
            if day > end
                || day < start - length
                || p.thread.as_ref().is_some_and(|id| own.contains(id))
            {
                continue;
            }
            if day < start {
                pair.previous.include(p);
                continue;
            }
            pair.current.include(p);
            let daily = activity.entry((day, id)).or_insert_with(|| SocialActivity {
                profile_id: id,
                day: day.to_string(),
                posts: None,
                replies: None,
            });
            if p.reply {
                *daily.replies.get_or_insert(0) += 1;
                continue;
            }
            *daily.posts.get_or_insert(0) += 1;
            self.posts.push(SocialPost {
                profile_id: id,
                id: p.external_id.clone(),
                url: p.url.clone(),
                text: p.text.clone(),
                published: timestamp(p.published),
                views: p.views,
                likes: p.likes,
                comments: p.comments,
                shares: p.shares,
                engagement: rate(p, pair.current.followers),
            });
        }
    }
}
