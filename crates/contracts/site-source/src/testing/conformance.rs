// SPDX-License-Identifier: Apache-2.0
//! What every source of the customer's own data holds to, in both forms.
//!
//! ```ignore
//! #[tokio::test]
//! async fn it_keeps_the_rules_of_a_source() {
//!     conformance::source(&RecordedBench::new()).await;
//! }
//! ```

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use ever_pinler_core::contract::{Call, CallError, Failure, Nothing};
use ever_pinler_plugin_api::testing::forms::{Form, both_forms};
use ever_pinler_test_utils::{call_in, two_workspaces};

use crate::{
    DataKind, Day, InspectAsk, SITE_NOT_SUPPORTED, ScopeKind, SearchDayAsk, SearchRow,
    SearchTotalsAsk, SearchType, SiteSource, SourceDescription, SourceProperty, UNKNOWN_PAGE_TOKEN,
    VisitDayAsk, VisitRow, check_inspection, check_search_row, check_search_total, check_visit_row,
    description_problems,
};

/// The most pages the suite follows for one day.
const MOST_PAGES: usize = 1_000;

/// The part before the domain of a property where the suite asks for the figures of a project below it:
/// `shop.example.com` for a property that covers `example.com`.
pub const PROJECT_BELOW: &str = "shop";

/// What the suite needs of the source it tests.
pub trait Bench: Send + Sync {
    /// The source under test, with its other side played by the bench.
    fn source(&self) -> Arc<dyn SiteSource>;

    /// A property the account reads.
    fn property(&self) -> String;

    /// A day with rows of every kind the source gives.
    fn day(&self) -> Day;

    /// A page of the property to inspect, for a source that gives the index.
    fn address(&self) -> Option<String>;
}

fn call() -> Call {
    let [workspace, _] = two_workspaces();
    call_in(&workspace)
}

/// Runs the whole suite against one source, in both forms.
///
/// # Panics
///
/// When the source breaks a rule of the contract.
pub async fn source(bench: &dyn Bench) {
    for (form, source) in both_forms::<dyn SiteSource>(bench.source()) {
        let description = it_describes_itself(&*source, form).await;
        let properties = it_lists_what_the_account_reads(&*source, form).await;
        let gives = |kind| description.gives.contains(&kind);
        if gives(DataKind::Search) {
            for search_type in &description.search_types {
                it_gives_search_rows(&*source, bench, *search_type, form).await;
            }
        } else {
            it_does_not_offer_search_rows(&*source, bench, form).await;
        }
        if gives(DataKind::Visits) {
            it_gives_visit_rows(&*source, bench, &description, form).await;
        } else {
            it_does_not_offer_visit_rows(&*source, bench, form).await;
        }
        let property = properties.iter().find(|one| one.id == bench.property());
        let property = property.expect("the bench's property is one the account reads");
        it_gives_a_project_its_own_figures(&*source, bench, &description, property, form).await;
        if gives(DataKind::Index) {
            it_inspects_a_page(&*source, bench, form).await;
        } else {
            it_does_not_offer_inspections(&*source, bench, form).await;
        }
        it_refuses_a_page_token_it_did_not_give(&*source, bench, &description, form).await;
    }
}

async fn it_describes_itself(source: &dyn SiteSource, form: Form) -> SourceDescription {
    let description = source.describe(&call(), Nothing {}).await;
    let description = description.expect("a description");
    let problems = description_problems(&description);
    assert!(
        problems.is_empty(),
        "{form:?}: the description contradicts itself: {problems:?}"
    );
    let configured = source.configured(&call(), Nothing {}).await;
    assert!(
        configured.expect("an answer"),
        "{form:?}: the bench's account is enough"
    );
    description
}

async fn it_lists_what_the_account_reads(
    source: &dyn SiteSource,
    form: Form,
) -> Vec<SourceProperty> {
    let properties = source.properties(&call(), Nothing {}).await;
    let properties = properties.expect("the properties");
    assert!(
        !properties.is_empty(),
        "{form:?}: the bench's account reads a property"
    );
    let ids: BTreeSet<&str> = properties.iter().map(|one| one.id.as_str()).collect();
    assert_eq!(
        ids.len(),
        properties.len(),
        "{form:?}: two properties with one id"
    );
    for property in &properties {
        assert!(
            !property.label.trim().is_empty(),
            "{form:?}: {} has no label",
            property.id
        );
        assert!(
            property.scope.is_well_made(),
            "{form:?}: the scope {:?} of {}",
            property.scope,
            property.id
        );
    }
    properties
}

async fn every_search_row(
    source: &dyn SiteSource,
    bench: &dyn Bench,
    search_type: SearchType,
    form: Form,
) -> Vec<SearchRow> {
    let mut rows = Vec::new();
    let mut page_token = None;
    for _ in 0..MOST_PAGES {
        let ask = SearchDayAsk {
            property: bench.property(),
            day: bench.day(),
            search_type,
            page_token,
        };
        let page = source
            .search_day(&call(), ask)
            .await
            .expect("a page of rows");
        let Some(next) = page.next else {
            rows.extend(page.rows);
            return rows;
        };
        assert!(
            !page.rows.is_empty(),
            "{form:?}: an empty page with a page after it"
        );
        rows.extend(page.rows);
        page_token = Some(next);
    }
    panic!("{form:?}: the pages of one day never end");
}

type Split = (String, &'static str);

async fn it_gives_search_rows(
    source: &dyn SiteSource,
    bench: &dyn Bench,
    search_type: SearchType,
    form: Form,
) {
    let rows = every_search_row(source, bench, search_type, form).await;
    assert!(
        !rows.is_empty(),
        "{form:?}: the bench's day has {search_type:?} rows"
    );
    let mut keys = BTreeSet::new();
    let mut summed: BTreeMap<Split, (u64, u64)> = BTreeMap::new();
    for row in &rows {
        let problem = check_search_row(row);
        assert_eq!(problem, None, "{form:?}: {row:?}");
        let key = (&row.query, &row.page, &row.country, row.device);
        assert!(keys.insert(key), "{form:?}: the row {key:?} came twice");
        let split = (row.country.clone(), row.device.as_str());
        let sum = summed.entry(split).or_default();
        *sum = (sum.0 + row.clicks, sum.1 + row.impressions);
    }
    let ask = SearchTotalsAsk {
        property: bench.property(),
        first: bench.day(),
        last: bench.day(),
        search_type,
        site: None,
    };
    let totals = source
        .search_totals(&call(), ask)
        .await
        .expect("the totals");
    let mut splits = BTreeSet::new();
    for total in &totals {
        assert_eq!(check_search_total(total), None, "{form:?}: {total:?}");
        assert_eq!(total.day, bench.day(), "{form:?}: a total of another day");
        let split = (total.country.clone(), total.device.as_str());
        assert!(
            splits.insert(split.clone()),
            "{form:?}: the total {split:?} came twice"
        );
        let (clicks, impressions) = summed.get(&split).copied().unwrap_or_default();
        let holds = total.clicks >= clicks && total.impressions >= impressions;
        assert!(holds, "{form:?}: the total {split:?} is less than its rows");
    }
    for split in summed.keys() {
        assert!(
            splits.contains(split),
            "{form:?}: rows of {split:?} without a total"
        );
    }
}

async fn it_gives_visit_rows(
    source: &dyn SiteSource,
    bench: &dyn Bench,
    description: &SourceDescription,
    form: Form,
) {
    let mut rows: Vec<VisitRow> = Vec::new();
    let mut page_token = None;
    for _ in 0..MOST_PAGES {
        let ask = VisitDayAsk {
            property: bench.property(),
            day: bench.day(),
            page_token,
            site: None,
        };
        let page = source
            .visit_day(&call(), ask)
            .await
            .expect("a page of rows");
        let last = page.next.is_none();
        rows.extend(page.rows);
        if last {
            break;
        }
        page_token = page.next;
    }
    assert!(!rows.is_empty(), "{form:?}: the bench's day has visits");
    let hosts = description.source_hosts;
    for row in &rows {
        let problem = check_visit_row(row, &description.measures, hosts);
        assert_eq!(problem, None, "{form:?}: {row:?}");
    }
}

/// A property may hold more than the site of a project. Asked for the site of the whole property the source gives what
/// it gives of the property, and asked for a project below the domain it gives that project's figures alone or says that
/// it cannot, never the figures of the whole domain.
async fn it_gives_a_project_its_own_figures(
    source: &dyn SiteSource,
    bench: &dyn Bench,
    description: &SourceDescription,
    property: &SourceProperty,
    form: Form,
) {
    let scope = &property.scope;
    let below = format!("{PROJECT_BELOW}.{}", scope.value);
    let own = match scope.kind {
        ScopeKind::Domain | ScopeKind::Site => scope.value.clone(),
        ScopeKind::Prefix => host_in(&scope.value),
    };
    if let Some(search_type) = description.search_types.first().copied() {
        let totals = async |site: Option<&str>| {
            let ask = SearchTotalsAsk {
                property: bench.property(),
                first: bench.day(),
                last: bench.day(),
                search_type,
                site: site.map(str::to_owned),
            };
            source.search_totals(&call(), ask).await
        };
        let whole = totals(None).await;
        assert_eq!(totals(Some(&own)).await, whole, "{form:?}: {own}");
        if scope.covers_site(&below) {
            assert_own(&totals(Some(&below)).await, &whole, form);
        }
    }
    if description.gives.contains(&DataKind::Visits) {
        let visits = async |site: Option<&str>| {
            let ask = VisitDayAsk {
                property: bench.property(),
                day: bench.day(),
                page_token: None,
                site: site.map(str::to_owned),
            };
            source.visit_day(&call(), ask).await.map(|page| page.rows)
        };
        let whole = visits(None).await;
        assert_eq!(visits(Some(&own)).await, whole, "{form:?}: {own}");
        if scope.covers_site(&below) {
            assert_own(&visits(Some(&below)).await, &whole, form);
        }
    }
}

/// The host of the address of a property.
fn host_in(address: &str) -> String {
    let rest = address.split_once("://").map_or(address, |(_, rest)| rest);
    let end = rest.find(['/', ':']).unwrap_or(rest.len());
    rest[..end].to_owned()
}

fn assert_own<T: PartialEq + std::fmt::Debug>(
    given: &Result<T, CallError>,
    whole: &Result<T, CallError>,
    form: Form,
) {
    match given {
        Ok(_) => assert_ne!(
            given, whole,
            "{form:?}: the figures of the whole domain for a project below it"
        ),
        Err(failed) => {
            assert_eq!(failed.kind, Failure::Permanent, "{form:?}: {failed:?}");
            assert_eq!(failed.code, SITE_NOT_SUPPORTED, "{form:?}: {failed:?}");
        }
    }
}

async fn it_inspects_a_page(source: &dyn SiteSource, bench: &dyn Bench, form: Form) {
    let address = bench.address().expect("a page to inspect");
    let ask = InspectAsk {
        property: bench.property(),
        address,
    };
    let answer = source.inspect(&call(), ask).await.expect("an answer");
    let inspection = answer.expect("the bench's page is inspected");
    assert_eq!(
        check_inspection(&inspection),
        None,
        "{form:?}: {inspection:?}"
    );
}

fn assert_not_offered(failed: &CallError, what: &str, form: Form) {
    assert_eq!(failed.kind, Failure::Permanent, "{form:?}: {what}");
    assert_eq!(failed.code, "not_offered", "{form:?}: {what}");
}

async fn it_does_not_offer_search_rows(source: &dyn SiteSource, bench: &dyn Bench, form: Form) {
    let ask = SearchDayAsk {
        property: bench.property(),
        day: bench.day(),
        search_type: SearchType::Web,
        page_token: None,
    };
    let failed = source
        .search_day(&call(), ask)
        .await
        .expect_err("not offered");
    assert_not_offered(&failed, "search rows", form);
    let totals = SearchTotalsAsk {
        property: bench.property(),
        first: bench.day(),
        last: bench.day(),
        search_type: SearchType::Web,
        site: None,
    };
    let failed = source
        .search_totals(&call(), totals)
        .await
        .expect_err("not offered");
    assert_not_offered(&failed, "search totals", form);
}

async fn it_does_not_offer_visit_rows(source: &dyn SiteSource, bench: &dyn Bench, form: Form) {
    let ask = VisitDayAsk {
        property: bench.property(),
        day: bench.day(),
        page_token: None,
        site: None,
    };
    let failed = source
        .visit_day(&call(), ask)
        .await
        .expect_err("not offered");
    assert_not_offered(&failed, "visit rows", form);
}

async fn it_does_not_offer_inspections(source: &dyn SiteSource, bench: &dyn Bench, form: Form) {
    let ask = InspectAsk {
        property: bench.property(),
        address: "https://example.com/".into(),
    };
    let failed = source.inspect(&call(), ask).await.expect_err("not offered");
    assert_not_offered(&failed, "inspections", form);
}

async fn it_refuses_a_page_token_it_did_not_give(
    source: &dyn SiteSource,
    bench: &dyn Bench,
    description: &SourceDescription,
    form: Form,
) {
    let token = Some("made-up token".to_owned());
    let failed = if description.gives.contains(&DataKind::Search) {
        let search_type = description.search_types[0];
        let ask = SearchDayAsk {
            property: bench.property(),
            day: bench.day(),
            search_type,
            page_token: token,
        };
        source.search_day(&call(), ask).await.expect_err("refused")
    } else if description.gives.contains(&DataKind::Visits) {
        let ask = VisitDayAsk {
            property: bench.property(),
            day: bench.day(),
            page_token: token,
            site: None,
        };
        source.visit_day(&call(), ask).await.expect_err("refused")
    } else {
        return;
    };
    assert_eq!(failed.kind, Failure::Permanent, "{form:?}: {failed:?}");
    assert_eq!(failed.code, UNKNOWN_PAGE_TOKEN, "{form:?}");
}
