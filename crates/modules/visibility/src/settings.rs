// SPDX-License-Identifier: Apache-2.0
//! What an operator sets for the whole installation, and what a workspace sets for itself.
//!
//! Prices, ceilings and caps of a workspace are its settings; the environment only holds what protects the installation.

use ever_pinler_core::env::{DeclaredEnv, EnvVar};
use ever_pinler_plugin_api::settings::Field;
use serde::Deserialize;

use crate::tables::kinds::CallKind;

const DAILY_SETUP_RUNS: u32 = 5;
const DAILY_SUGGESTIONS: u32 = 50;
const DAILY_TRANSLATIONS: u32 = 50;
const DAILY_OPPORTUNITY_RUNS: u32 = 5;
/// Each run labels up to 100 waiting prompts.
const DAILY_LABEL_RUNS: u32 = 50;
/// The most months an answer is kept, short of keeping it always.
pub(crate) const MOST_MONTHS: u32 = 1_200;
/// The variable of the operator's own number of months.
const RETENTION: &str = "PINLER_VISIBILITY_RETENTION_MONTHS";
/// The variable of the cited pages read in a day, and what it is when unset.
const PAGE_READS: &str = "PINLER_VISIBILITY_CITED_PAGE_READS_PER_DAY";
const DAILY_PAGE_READS: u64 = 500;
/// What the operator writes there to keep every answer.
const FOREVER: &str = "forever";
/// The prompts of a project that are asked, until the plan of a workspace sets its own number.
const PROMPTS_PER_PROJECT: u32 = 200;
/// What reading one answer by the judge model costs, in US cents, until model prices come from the plugins.
const JUDGE_CENTS_PER_ANSWER: f64 = 0.1;

/// The caps a workspace set, with the defaults of [`fields`] where it set nothing. The other settings are read where they
/// are used.
#[derive(Debug, Clone, Deserialize)]
pub(crate) struct Caps {
    #[serde(rename = "daily_setup_runs", default = "daily_setup_runs")]
    setup_runs: u32,
    #[serde(rename = "daily_suggestions", default = "daily_suggestions")]
    suggestions: u32,
    #[serde(rename = "daily_translations", default = "daily_translations")]
    translations: u32,
    #[serde(rename = "daily_opportunity_runs", default = "daily_opportunity_runs")]
    opportunity_runs: u32,
    #[serde(rename = "daily_label_runs", default = "daily_label_runs")]
    label_runs: u32,
}

const fn daily_setup_runs() -> u32 {
    DAILY_SETUP_RUNS
}

const fn daily_suggestions() -> u32 {
    DAILY_SUGGESTIONS
}

const fn daily_translations() -> u32 {
    DAILY_TRANSLATIONS
}

const fn daily_opportunity_runs() -> u32 {
    DAILY_OPPORTUNITY_RUNS
}

const fn daily_label_runs() -> u32 {
    DAILY_LABEL_RUNS
}

impl Caps {
    /// The calls of a kind a workspace may make in a day. Calls of tracking have no cap of their own: the monthly ceiling
    /// holds them.
    pub(crate) const fn daily_cap(&self, kind: CallKind) -> Option<u32> {
        match kind {
            CallKind::Setup => Some(self.setup_runs),
            CallKind::Suggest => Some(self.suggestions),
            CallKind::Translate => Some(self.translations),
            CallKind::Opportunities => Some(self.opportunity_runs),
            CallKind::Label => Some(self.label_runs),
            CallKind::Judge => None,
        }
    }
}

/// How many prompts of a project are asked: the oldest that are on, up to this number.
#[derive(Debug, Clone, Copy, Deserialize)]
pub(crate) struct PromptCap {
    #[serde(rename = "prompts_per_project", default = "prompts_per_project")]
    pub(crate) prompts: u32,
}

const fn prompts_per_project() -> u32 {
    PROMPTS_PER_PROJECT
}

/// How many months the operator keeps an answer of a project whose owner chose nothing; none keeps all of them. A value
/// that is neither refuses the start: read as a number it is not, it would remove answers nobody meant.
pub(crate) fn operator_months(env: &DeclaredEnv) -> Result<Option<u32>, String> {
    let written = env.get(RETENTION).unwrap_or_default().trim();
    if written.is_empty() || written.eq_ignore_ascii_case(FOREVER) {
        return Ok(None);
    }
    let months = written.parse().ok();
    let months = months.filter(|months| (1..=MOST_MONTHS).contains(months));
    months.map(Some).ok_or_else(|| {
        format!(
            "{RETENTION} must be a whole number of months from 1 to {MOST_MONTHS}, or {FOREVER}."
        )
    })
}

/// How many cited pages the operator lets be read for one workspace in a day; none with 0.
pub(crate) fn operator_page_reads(env: &DeclaredEnv) -> Result<u64, String> {
    let written = env.get(PAGE_READS).unwrap_or_default().trim();
    if written.is_empty() {
        return Ok(DAILY_PAGE_READS);
    }
    let number = written.parse();
    number.map_err(|_| format!("{PAGE_READS} must be a whole number of pages, or 0 for none."))
}

/// The same, once the server started with it.
pub(crate) fn pages_a_day(env: &DeclaredEnv) -> u64 {
    operator_page_reads(env).unwrap_or(DAILY_PAGE_READS)
}

/// The monthly ceiling a workspace set, in US dollars; none means 125 percent of the projection.
#[derive(Debug, Clone, Copy, Deserialize)]
pub(crate) struct Ceiling {
    #[serde(rename = "monthly_ceiling", default)]
    dollars: Option<f64>,
}

impl Ceiling {
    /// The ceiling it set, in millionths of a US dollar.
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "an amount of at least zero, rounded to whole millionths"
    )]
    pub(crate) fn micros(&self) -> Option<u64> {
        self.dollars
            .map(|dollars| (dollars.max(0.0) * 1_000_000.0).round() as u64)
    }
}

/// The prices a workspace sets where no plugin gives them.
#[derive(Debug, Clone, Deserialize)]
pub(crate) struct Prices {
    #[serde(rename = "judge_cents_per_answer", default = "judge_cents_per_answer")]
    judge_cents: f64,
}

const fn judge_cents_per_answer() -> f64 {
    JUDGE_CENTS_PER_ANSWER
}

impl Prices {
    /// What the judge model costs per answer, in millionths of a US dollar.
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "a price of at least zero, rounded to whole millionths"
    )]
    pub(crate) fn judge_micros(&self) -> u64 {
        (self.judge_cents.max(0.0) * 10_000.0).round() as u64
    }
}

/// A daily cap of model calls a workspace sets.
fn cap(key: &str, label: &str, default: u32) -> Field {
    Field::whole_number(key, label, 0, 1000)
        .default(default)
        .help("Counted per workspace from midnight UTC. Zero turns it off.")
}

/// The variables an operator may set, with their values when unset.
pub(crate) fn variables() -> Vec<EnvVar> {
    let variable = |name: &str, default: &str, description: &str| {
        EnvVar::optional(format!("PINLER_VISIBILITY_{name}"), description).or(default)
    };
    vec![
        variable(
            "MAX_SAMPLES_PER_DAY",
            "7",
            "The most samples a day one prompt may have on one engine.",
        ),
        variable(
            "SWEEP_MINUTES",
            "5",
            "How often, in minutes, late and lost samples are looked for.",
        ),
        variable(
            "CITED_PAGE_READS_PER_DAY",
            "500",
            "The most cited pages read for one workspace in a day.",
        ),
        variable(
            "RETENTION_MONTHS",
            FOREVER,
            "How many months the answers of a project are kept when its owner chose nothing: a whole number from 1 to 1200, or forever. Its owner is told two weeks before any leave. Empty: forever.",
        ),
        variable(
            "DAILY_TEST_PROMPT",
            "",
            "A question asked once a day on every route of an answer engine set up with the operator's account, to tell a route that works from one that fails. The operator pays for it; no workspace is charged and no ceiling counts it. Empty: off.",
        ),
        variable(
            "FREE_CHECK_DAILY",
            "200",
            "The free checks a day on the website, all visitors together.",
        ),
    ]
}

/// The settings of a workspace.
pub(crate) fn fields() -> Vec<Field> {
    vec![
        Field::number("monthly_ceiling", "Monthly spending ceiling in US dollars")
            .at_least(0.0)
            .help(
                "No sample starts that would pass it. Empty means 125 percent of the projection.",
            ),
        Field::whole_number(
            "prompts_per_project",
            "Prompts asked per project",
            1,
            10_000,
        )
        .default(PROMPTS_PER_PROJECT)
        .help("The plan's number. After a lower one, the oldest prompts keep being asked."),
        Field::number(
            "judge_cents_per_answer",
            "Judge price per answer in US cents",
        )
        .at_least(0.0)
        .default(JUDGE_CENTS_PER_ANSWER)
        .help("What the judge model costs to read one answer, for the monthly projection."),
        cap(
            "daily_setup_runs",
            "Set-up research runs a day",
            DAILY_SETUP_RUNS,
        ),
        cap(
            "daily_suggestions",
            "Prompt suggestions a day",
            DAILY_SUGGESTIONS,
        ),
        cap(
            "daily_translations",
            "Prompt translations a day",
            DAILY_TRANSLATIONS,
        ),
        cap(
            "daily_opportunity_runs",
            "Opportunity lists made by hand a day",
            DAILY_OPPORTUNITY_RUNS,
        ),
        cap(
            "daily_label_runs",
            "Intent and stage labelling runs a day",
            DAILY_LABEL_RUNS,
        ),
    ]
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use ever_pinler_core::env::Env;
    use ever_pinler_module_api::Module as _;

    use super::*;
    use crate::VisibilityModule;

    #[test]
    fn a_workspace_that_set_nothing_has_the_defaults_of_its_fields() {
        let settings: Caps = serde_json::from_value(serde_json::json!({})).expect("settings");
        assert_eq!(settings.daily_cap(CallKind::Setup), Some(DAILY_SETUP_RUNS));
        assert_eq!(settings.daily_cap(CallKind::Label), Some(DAILY_LABEL_RUNS));
        assert_eq!(settings.daily_cap(CallKind::Judge), None);
        let fields = fields();
        let defaults: Vec<_> = fields
            .iter()
            .filter_map(|field| field.default.clone())
            .collect();
        let caps = [
            DAILY_SETUP_RUNS,
            DAILY_SUGGESTIONS,
            DAILY_TRANSLATIONS,
            DAILY_OPPORTUNITY_RUNS,
            DAILY_LABEL_RUNS,
        ]
        .map(serde_json::Value::from);
        let expected = [
            [PROMPTS_PER_PROJECT.into(), JUDGE_CENTS_PER_ANSWER.into()].as_slice(),
            &caps,
        ]
        .concat();
        assert_eq!(defaults, expected);
        let cap: PromptCap = serde_json::from_value(serde_json::json!({})).expect("a cap");
        assert_eq!(cap.prompts, PROMPTS_PER_PROJECT);
        let prices: Prices = serde_json::from_value(serde_json::json!({})).expect("prices");
        assert_eq!(prices.judge_micros(), 1_000);
        let unset: Ceiling = serde_json::from_value(serde_json::json!({})).expect("no ceiling");
        assert_eq!(unset.micros(), None);
        let set: Ceiling = serde_json::from_value(serde_json::json!({ "monthly_ceiling": 148.5 }))
            .expect("a ceiling");
        assert_eq!(set.micros(), Some(148_500_000));
    }

    #[test]
    fn the_operator_keeps_answers_for_1_to_1200_months_or_forever_and_nothing_else_starts() {
        let months = |written: &str| {
            let values = [(RETENTION.to_owned(), written.to_owned())];
            let env = Env::from_source(HashMap::from(values));
            operator_months(&env.declared(&variables()).expect("the variables"))
        };
        for forever in ["", "  ", "forever", "Forever"] {
            assert_eq!(months(forever), Ok(None), "{forever:?}");
        }
        assert_eq!(months("1"), Ok(Some(1)));
        assert_eq!(months(" 1200 "), Ok(Some(1_200)));
        for wrong in ["0", "1201", "-1", "13 months", "13.5", "never"] {
            let values = [(RETENTION.to_owned(), wrong.to_owned())];
            let env = Env::from_source(HashMap::from(values)).declared(&variables());
            let problems = VisibilityModule.settings_problems(&env.expect("the variables"));
            assert_eq!(problems.len(), 1, "{wrong:?} starts");
            assert!(problems[0].contains("from 1 to 1200, or forever"));
        }
        assert_eq!(operator_months(&DeclaredEnv::default()), Ok(None));
    }

    #[test]
    fn a_number_of_page_reads_that_does_not_read_stops_the_start() {
        let env = |written: &str| {
            let values = [(PAGE_READS.to_owned(), written.to_owned())];
            let env = Env::from_source(HashMap::from(values));
            env.declared(&variables()).expect("the variables")
        };
        for (written, reads) in [("", 500), (" 40 ", 40), ("0", 0)] {
            assert_eq!(pages_a_day(&env(written)), reads, "{written:?}");
            let problems = VisibilityModule.settings_problems(&env(written));
            assert_eq!(problems, Vec::<String>::new(), "{written:?}");
        }
        for wrong in ["none", "-1", "2.5", "1 000"] {
            let problems = VisibilityModule.settings_problems(&env(wrong));
            assert_eq!(problems.len(), 1, "{wrong:?} starts");
            assert!(problems[0].contains(PAGE_READS), "{problems:?}");
        }
    }

    #[test]
    fn every_variable_has_its_value_when_unset() {
        let unset: Vec<_> = variables()
            .into_iter()
            .filter(|variable| variable.default.is_none() || variable.required || variable.secret)
            .map(|variable| variable.name)
            .collect();
        assert_eq!(unset, Vec::<String>::new());
    }
}
