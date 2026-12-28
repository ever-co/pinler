// SPDX-License-Identifier: Apache-2.0
//! Which group speaks to a crawler, and which of its rules decides about a path.

use std::collections::HashMap;

use serde::Serialize;

use crate::parse::{Group, Parsed, Rule, RuleType, is_every_crawler, product_token};
use crate::paths::{Pattern, comparable, is_robots_file, requested};

/// Whether a crawler may fetch a path, and what decided it.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Verdict {
    /// Whether it may.
    pub allowed: bool,
    /// The group that speaks to the crawler. Several groups for it come as one.
    pub group: Option<Group>,
    /// The rule that decided. None: no rule fits, so the path is open.
    pub rule: Option<Rule>,
}

/// Says whether a crawler may fetch an address or a path, and which group and rule decided it.
///
/// `crawler` is the product token, such as `Googlebot-Image`; `address` is a full address or a path with its query.
#[must_use]
pub fn verdict(parsed: &Parsed, crawler: &str, address: &str) -> Verdict {
    let obeyed = obeyed(&parsed.groups, crawler);
    let rules = Rules::of(&parsed.groups, &obeyed);
    let rule = Requested::of(address).and_then(|path| rules.held_against(&path).decide(&obeyed));
    Verdict {
        allowed: is_open(rule),
        rule: rule.cloned(),
        group: merged(&parsed.groups, &obeyed),
    }
}

/// Whether a path is open when this rule decides about it.
pub(crate) fn is_open(rule: Option<&Rule>) -> bool {
    rule.is_none_or(|rule| rule.kind == RuleType::Allow)
}

/// The places of the groups a crawler obeys, in the order of the file.
pub(crate) fn obeyed(groups: &[Group], crawler: &str) -> Vec<usize> {
    let token = product_token(crawler).to_ascii_lowercase();
    for name in [token.as_str(), fallback(&token)] {
        let named = places(groups, |agent| {
            product_token(agent).eq_ignore_ascii_case(name)
        });
        if !name.is_empty() && !named.is_empty() {
            return named;
        }
    }
    places(groups, is_every_crawler)
}

fn places(groups: &[Group], is_meant: impl Fn(&str) -> bool) -> Vec<usize> {
    let names_it = |group: &Group| group.user_agents.iter().any(|agent| is_meant(agent));
    let groups = groups.iter().enumerate();
    let named = groups.filter(|(_, group)| names_it(group));
    named.map(|(place, _)| place).collect()
}

/// RFC 9309 finds a group by the exact product token of a crawler. Google documents that its image, news and video
/// crawlers obey the groups of Googlebot when no group names them.
fn fallback(token: &str) -> &'static str {
    match token {
        "googlebot-image" | "googlebot-news" | "googlebot-video" => "googlebot",
        _ => "",
    }
}

/// Several groups for one crawler count as one, with the first crawl delay any of them names.
fn merged(groups: &[Group], obeyed: &[usize]) -> Option<Group> {
    let (first, others) = obeyed.split_first()?;
    let mut whole = groups[*first].clone();
    for place in others {
        let group = &groups[*place];
        whole.user_agents.extend(group.user_agents.iter().cloned());
        whole.rules.extend(group.rules.iter().cloned());
        whole.crawl_delay = whole.crawl_delay.or(group.crawl_delay);
    }
    Some(whole)
}

/// A path in the form in which it is compared.
pub(crate) struct Requested(String);

impl Requested {
    /// None: it is the robots file itself, which every crawler may read.
    pub(crate) fn of(address: &str) -> Option<Self> {
        let path = requested(address);
        (!is_robots_file(&path)).then(|| Self(comparable(&path)))
    }

    pub(crate) fn len(&self) -> usize {
        self.0.len()
    }
}

/// The rules of the groups somebody obeys with their patterns, made once for every crawler and every path.
pub(crate) struct Rules<'a>(HashMap<usize, Vec<(&'a Rule, Pattern)>>);

impl<'a> Rules<'a> {
    pub(crate) fn of(groups: &'a [Group], places: &[usize]) -> Self {
        let mut made = HashMap::new();
        for place in places {
            made.entry(*place).or_insert_with(|| {
                let rules = groups[*place].rules.iter();
                rules.map(|rule| (rule, Pattern::of(&rule.path))).collect()
            });
        }
        Self(made)
    }

    /// How many there are.
    pub(crate) fn count(&self) -> usize {
        self.0.values().map(Vec::len).sum()
    }

    /// Holds each rule against a path, once for all crawlers.
    pub(crate) fn held_against(&self, Requested(path): &Requested) -> Fitting<'a> {
        let mut fitting = HashMap::new();
        for (place, rules) in &self.0 {
            let mut best = None;
            for (rule, pattern) in rules {
                let one = (*rule, pattern.length);
                if wins(one, best) && pattern.fits(path) {
                    best = Some(one);
                }
            }
            fitting.extend(best.map(|best| (*place, best)));
        }
        Fitting(fitting)
    }
}

/// The rule of each group that fits a path, with the length of its pattern.
pub(crate) struct Fitting<'a>(HashMap<usize, (&'a Rule, usize)>);

impl<'a> Fitting<'a> {
    /// The rule of these groups that decides. The longest pattern wins, and `Allow` wins a tie.
    pub(crate) fn decide(&self, places: &[usize]) -> Option<&'a Rule> {
        let mut best = None;
        for one in places.iter().filter_map(|place| self.0.get(place)) {
            if wins(*one, best) {
                best = Some(*one);
            }
        }
        best.map(|(rule, _)| rule)
    }
}

/// Whether a rule with a pattern of this length decides, and not the best one so far.
fn wins((rule, length): (&Rule, usize), best: Option<(&Rule, usize)>) -> bool {
    let Some((_, longest)) = best else {
        return length > 0;
    };
    length > longest || (length == longest && rule.kind == RuleType::Allow)
}
