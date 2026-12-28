// SPDX-License-Identifier: Apache-2.0
//! What every host holds to that says who took part in a repository.
//!
//! The repository of the sample needs people in at least two pages, among them a program, which never comes back. A
//! host that cannot say who took part does not run this suite.

use std::collections::BTreeSet;

use ever_pinler_core::contract::{Answer, Failure};
use ever_pinler_plugin_api::testing::forms::{Form, both_forms};
use time::{Duration, OffsetDateTime};

use super::conformance::{Bench, Situation, call, same};
use crate::{Around, AroundPage, Host, Part, SourceControl, TookPart};

const PARTS: [Part; 5] = [
    Part::Change,
    Part::Review,
    Part::Issue,
    Part::Discussion,
    Part::Fork,
];

/// More pages than a sample has. A cursor that leads nowhere would go on for ever.
const MOST_PAGES: usize = 50;

fn around(repository: &str, parts: &[Part], since: OffsetDateTime) -> Around {
    Around {
        repository: repository.to_owned(),
        parts: parts.to_vec(),
        since,
        cursor: None,
    }
}

/// Every page, joined, with the number of pages.
async fn everyone(source: &dyn SourceControl, mut asked: Around) -> (Vec<TookPart>, usize) {
    let mut people = Vec::new();
    let mut page = 0;
    loop {
        page += 1;
        assert!(
            page <= MOST_PAGES,
            "the pages do not end after {MOST_PAGES}"
        );
        let AroundPage {
            people: more,
            cursor,
            limit,
        } = source
            .people_around(&call(), asked.clone())
            .await
            .expect("a page");
        people.extend(more);
        if let Some(limit) = limit {
            assert!(limit.left <= limit.of, "{limit:?}");
        }
        match cursor {
            Some(next) => {
                assert_ne!(Some(&next), asked.cursor.as_ref(), "a page leads on");
                asked.cursor = Some(next);
            }
            None => return (people, page),
        }
    }
}

/// Runs the suite against one host, in both forms.
pub async fn people(bench: &dyn Bench) {
    let sample = bench.sample();
    for (form, source) in both_forms::<dyn SourceControl>(bench.source()) {
        let (all, pages) = everyone(
            &*source,
            around(&sample.upstream, &PARTS, OffsetDateTime::UNIX_EPOCH),
        )
        .await;
        assert!(pages > 1, "{form:?}: the sample needs a second page");
        assert!(!all.is_empty(), "{form:?}: the sample needs people");
        for one in &all {
            it_says_what_somebody_did_and_no_more(one, form);
        }
        each_part_is_asked_for_alone(&*source, &sample.upstream, &all, form).await;
        a_moment_leaves_out_what_came_before(&*source, &sample.upstream, &all, form).await;

        let nothing_asked = around(&sample.upstream, &[], OffsetDateTime::UNIX_EPOCH);
        let (nobody, _) = everyone(&*source, nothing_asked).await;
        assert!(nobody.is_empty(), "{form:?}: nothing was asked for");
        let absent = around(&sample.absent, &PARTS, OffsetDateTime::UNIX_EPOCH);
        let (nobody, _) = everyone(&*source, absent).await;
        assert!(nobody.is_empty(), "{form:?}: no repository, nobody");
        a_failure_says_what_was_tried(bench, &*source, &sample.upstream, form).await;
    }
}

fn it_says_what_somebody_did_and_no_more(one: &TookPart, form: Form) {
    let case = format!("{form:?} {one:?}");
    assert!(!one.login.is_empty(), "{case}");
    assert!(!one.login.ends_with("[bot]"), "{case}: a program is nobody");
    for page in [&one.link, &one.record] {
        assert!(page.starts_with("https://"), "{case}");
    }
    let written = serde_json::to_string(one).expect("JSON");
    assert!(!written.contains('@'), "{case}: an address");
}

async fn each_part_is_asked_for_alone(
    source: &dyn SourceControl,
    repository: &str,
    all: &[TookPart],
    form: Form,
) {
    let key = |one: &TookPart| (one.part, one.login.clone(), one.record.clone());
    let mut found = BTreeSet::new();
    for part in PARTS {
        let asked = around(repository, &[part], OffsetDateTime::UNIX_EPOCH);
        let (people, _) = everyone(source, asked).await;
        for one in &people {
            assert_eq!(one.part, part, "{form:?}: only what was asked");
        }
        found.extend(people.iter().map(key));
    }
    let together: BTreeSet<_> = all.iter().map(key).collect();
    assert_eq!(found, together, "{form:?}: one by one and all at once");
}

async fn a_moment_leaves_out_what_came_before(
    source: &dyn SourceControl,
    repository: &str,
    all: &[TookPart],
    form: Form,
) {
    let newest = all.iter().map(|one| one.at).max().expect("somebody");
    let (latest, _) = everyone(source, around(repository, &PARTS, newest)).await;
    assert!(!latest.is_empty(), "{form:?}: the moment itself counts");
    assert!(latest.iter().all(|one| one.at == newest), "{form:?}");
    let later = around(repository, &PARTS, newest + Duration::seconds(1));
    let (nobody, _) = everyone(source, later).await;
    assert!(nobody.is_empty(), "{form:?}: nobody after the newest");
}

async fn a_failure_says_what_was_tried(
    bench: &dyn Bench,
    source: &dyn SourceControl,
    repository: &str,
    form: Form,
) {
    let name = bench.host();
    let host = Host(&name);
    let asked = around(repository, &PARTS, OffsetDateTime::UNIX_EPOCH);
    let step = asked.step();
    let cases = [
        (Situation::Unreachable, host.unreachable()),
        (Situation::Status(401), host.refused(401, &step)),
        (Situation::Status(403), host.refused(403, &step)),
        (Situation::Status(500), host.refused(500, &step)),
        (Situation::TooLarge, host.too_much()),
    ];
    for (situation, expected) in cases {
        if !bench.next(situation).await {
            continue;
        }
        let answer = source.people_around(&call(), asked.clone()).await;
        let error = answer.expect_err("a failure");
        let case = format!("{form:?} {situation:?}");
        assert!(
            same(&error, &expected),
            "{case}: {error:?}, expected {expected:?}"
        );
    }
    if bench.next(Situation::Limited).await {
        let answer: Answer<AroundPage> = source.people_around(&call(), asked).await;
        let error = answer.expect_err("a limit");
        assert_eq!(error.kind, Failure::Retry, "{form:?}: {error:?}");
        let waits = error.wait_seconds.is_some_and(|seconds| seconds > 0);
        assert!(
            waits,
            "{form:?}: a search goes on by itself after the limit"
        );
    }
}
