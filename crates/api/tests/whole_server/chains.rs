// SPDX-License-Identifier: Apache-2.0
//! Work that goes on by itself in every module of this build: a job that queues the next one of its kind when it ends.
//!
//! While a module is off for a workspace its jobs wait, and after a week the host cancels them. A module that queues its
//! next job only from the one before would then stay silent for good once it is on again, and nobody would see why.

mod begin;
mod product;

use std::collections::BTreeSet;

use ever_pinler_api::compose;
use ever_pinler_core::PLATFORM_VERSION;
use ever_pinler_core::env::Env;
use ever_pinler_plugin_api::Version;
use ever_pinler_plugin_host::Installation;
use time::Duration;

/// The jobs that go on by themselves, by module and kind. Each has to begin again once its module is on again, which is
/// what `ever_pinler_module_api::resumed` is for, unless its end queues the next one also when the host cancelled it.
const GOES_ON: &[(&str, &str)] = &[
    ("mentions", "check-placement"),
    ("research", "schedule-due"),
    ("site-data", "daily"),
    ("site-data", "inspect"),
    ("submissions", "check-link-back"),
    ("submissions", "check-submission"),
    ("submissions", "discover-destinations"),
    ("visibility", "plan-samples"),
    ("visibility", "read-cited-pages"),
    ("visibility", "remove-old-answers"),
    ("visibility", "watch-figures"),
];

/// The jobs for one thing each. The end of such a job says what became of it, and nothing waits for the next.
const ENDS: &[(&str, &str)] = &[
    ("alerts", "deliver"),
    ("audits", "crawl-round"),
    ("content", "deliver"),
    ("content", "write-article"),
    ("content", "write-tool"),
    ("mentions", "write-pitch"),
    ("people", "compare-people"),
    ("people", "forget-fields"),
    ("platform", "check-settings"),
    ("projects", "look-again"),
    ("research", "collect"),
    ("site-data", "import"),
    ("submissions", "fill-demo"),
    ("submissions", "send-submission"),
    ("submissions", "summarise-submissions"),
    ("templates", "try-links"),
    ("toolbox", "ask-about-work"),
    ("toolbox", "end-lost-run"),
    ("toolbox", "erase-runs"),
    ("toolbox", "run-recipe"),
    ("toolbox", "run-tool"),
    ("visibility", "collect-answer"),
    ("visibility", "count-days"),
    ("visibility", "delete-tracking"),
    ("visibility", "import-answers"),
    ("visibility", "label-prompts"),
    ("visibility", "read-answers"),
    ("visibility", "sample-answer"),
    ("visibility", "setup-research"),
];

/// The jobs of a list, by module and kind. A list says nothing of its length, so two branches can each add a job.
fn named(list: &[(&str, &str)]) -> BTreeSet<(String, String)> {
    let named = list.iter();
    let named = named.map(|(module, kind)| ((*module).to_owned(), (*kind).to_owned()));
    let set: BTreeSet<_> = named.collect();
    assert_eq!(set.len(), list.len(), "a list names each job once");
    set
}

/// The weekly look waits up to seven days, and a job that waits for its module is cancelled seven days after that.
const LONG_ENOUGH: u32 = 16;

#[test]
fn every_kind_of_job_is_known_to_go_on_or_to_end() {
    let version = Version::parse(PLATFORM_VERSION).expect("a version");
    let env = Env::from_source(std::collections::HashMap::<String, String>::new());
    let installation = Installation::of(&compose(), &env, &version).expect("a sound build");
    let mut declared = BTreeSet::new();
    for module in installation.modules() {
        for job in module.module.jobs() {
            declared.insert((module.id.to_string(), job.kind.to_string()));
        }
    }
    let (goes_on, ends) = (named(GOES_ON), named(ENDS));
    let in_both: Vec<_> = goes_on.intersection(&ends).collect();
    assert!(in_both.is_empty(), "a job goes on or ends: {in_both:?}");
    let known: BTreeSet<_> = goes_on.union(&ends).cloned().collect();
    let new: Vec<_> = declared.difference(&known).collect();
    let gone: Vec<_> = known.difference(&declared).collect();
    assert!(
        new.is_empty() && gone.is_empty(),
        "each kind of job goes on by itself or ends, and the list it belongs to names it.\n\
         In a module and in neither list: {new:?}\nIn a list and in no module: {gone:?}"
    );
}

#[tokio::test]
async fn what_goes_on_by_itself_begins_again_once_after_a_module_was_off_for_two_weeks() {
    let watched = begin::server().await;
    let server = &watched.server;
    begin::begin(&watched).await;
    server.work_after(Duration::ZERO).await;
    watched.days(3).await;
    let before = server.waiting(GOES_ON).await;
    let kinds: BTreeSet<_> = before.keys().map(|(kind, _)| kind.clone()).collect();
    assert_eq!(kinds, named(GOES_ON), "each of them waits for its turn");
    assert!(before.values().all(|jobs| *jobs == 1), "{before:#?}");

    let mut off = Vec::new();
    for module in server.modules() {
        if watched.switch(&module, false).await {
            off.push(module);
        }
    }
    watched.days(LONG_ENOUGH).await;
    let left = server.waiting(GOES_ON).await;
    let left: BTreeSet<_> = left.into_keys().map(|((module, _), _)| module).collect();
    assert_eq!(
        left,
        BTreeSet::from(["research".to_owned()]),
        "the host cancelled the others"
    );

    for module in off {
        assert!(watched.switch(&module, true).await, "{module}");
    }
    server.work_after(Duration::ZERO).await;
    assert_eq!(server.waiting(GOES_ON).await, before);
    watched.days(2).await;
    assert_eq!(server.waiting(GOES_ON).await, before, "two days later");
}
