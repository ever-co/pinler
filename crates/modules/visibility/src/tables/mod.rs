// SPDX-License-Identifier: Apache-2.0
//! The tables of this module, as its code asks for them. Only this module reads them; references run only between them.

pub(crate) mod answers;
pub(crate) mod days;
pub(crate) mod judged;
pub(crate) mod kinds;
pub(crate) mod setup;
pub(crate) mod weeks;
pub(crate) mod work;

use ever_pinler_core::name::TableName;
use ever_pinler_db::{NoPolicy, TableDecl};

use self::answers::{answer, answer_extra, answer_search, citation, page, slot};
use self::days::{day_company, day_domain, day_pair, day_read, day_search, setting_day, stale_day};
use self::judged::{claim, fact, name_seen, verdict};
use self::setup::{
    brand, company, company_domain, company_name, engine, market, notice, pause, persona, prompt,
    prompt_tag, retention, source_kind,
};
use self::weeks::{week_company, week_pair, week_read};
use self::work::{
    comment, deletion, import, judge_report, model_call, opportunity, opportunity_item, rebuild,
    report, route_test, setup_run,
};

/// The tables in the order they are made: a table comes after every table it refers to.
pub(crate) fn declared() -> Vec<TableDecl> {
    let table = |name: &'static str| TableDecl::workspace(TableName::from_static(name));
    vec![
        table("visibility_brands").entity(brand::Entity),
        table("visibility_companies").entity(company::Entity),
        table("visibility_company_names").entity(company_name::Entity),
        table("visibility_company_domains").entity(company_domain::Entity),
        table("visibility_personas").entity(persona::Entity),
        table("visibility_markets").entity(market::Entity),
        table("visibility_prompts").entity(prompt::Entity),
        table("visibility_prompt_tags").entity(prompt_tag::Entity),
        table("visibility_engines").entity(engine::Entity),
        table("visibility_source_kinds").entity(source_kind::Entity),
        table("visibility_slots").entity(slot::Entity),
        table("visibility_answers").entity(answer::Entity),
        table("visibility_answer_searches").entity(answer_search::Entity),
        table("visibility_answer_extras").entity(answer_extra::Entity),
        table("visibility_citations").entity(citation::Entity),
        table("visibility_pages").entity(page::Entity),
        table("visibility_verdicts").entity(verdict::Entity),
        table("visibility_facts").entity(fact::Entity),
        table("visibility_claims").entity(claim::Entity),
        table("visibility_day_pairs").entity(day_pair::Entity),
        table("visibility_day_companies").entity(day_company::Entity),
        table("visibility_day_domains").entity(day_domain::Entity),
        table("visibility_day_searches").entity(day_search::Entity),
        table("visibility_rebuilds").entity(rebuild::Entity),
        table("visibility_opportunities").entity(opportunity::Entity),
        table("visibility_opportunity_items").entity(opportunity_item::Entity),
        table("visibility_comments").entity(comment::Entity),
        table("visibility_reports").entity(report::Entity),
        table("visibility_model_calls").entity(model_call::Entity),
        table("visibility_setup_runs").entity(setup_run::Entity),
        table("visibility_imports").entity(import::Entity),
        table("visibility_pauses").entity(pause::Entity),
        table("visibility_deletions").entity(deletion::Entity),
        table("visibility_stale_days").entity(stale_day::Entity),
        table("visibility_retentions").entity(retention::Entity),
        table("visibility_day_reads").entity(day_read::Entity),
        table("visibility_notices").entity(notice::Entity),
        table("visibility_setting_days").entity(setting_day::Entity),
        table("visibility_names_seen").entity(name_seen::Entity),
        table("visibility_week_pairs").entity(week_pair::Entity),
        table("visibility_week_reads").entity(week_read::Entity),
        table("visibility_week_companies").entity(week_company::Entity),
        TableDecl::listed(
            TableName::from_static("visibility_judge_reports"),
            NoPolicy::Installation,
            "How each version of the judge did on the labelled set holds for every workspace alike.",
        )
        .entity(judge_report::Entity),
        TableDecl::listed(
            TableName::from_static("visibility_route_tests"),
            NoPolicy::Installation,
            "The daily test question is asked with the operator's account, for every workspace alike.",
        )
        .entity(route_test::Entity),
    ]
}

#[cfg(test)]
pub(crate) mod tests;
