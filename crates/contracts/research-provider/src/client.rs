// SPDX-License-Identifier: Apache-2.0
//! What a module calls a provider through. It keeps the rules the old list of providers kept around every call, with
//! the same four sentences.

use std::sync::Arc;

use ever_pinler_core::contract::{Answer, Call, CallError, Contract, Nothing};
use ever_pinler_plugin_api::client::{
    LARGEST_RESULT, log_only, within_size, without_zero_characters,
};
use ever_pinler_plugin_api::manifest::{Manifest, Metering, Offer};
use serde_json::{Map, Value};

use crate::{
    KeywordOverview, KeywordOverviewRequest, Plan, ResearchProvider, RunRequest, RunResult,
    ServedRun,
};

/// What a person reads when a plan names an offer the provider does not have.
pub const UNKNOWN_OPERATION: &str = "Unknown research operation.";

/// What a person reads when a provider plans a count of calls out of range.
pub const INVALID_COUNT: &str = "The provider returned an invalid metered call count.";

/// What the log keeps when a run names an offer the provider does not have.
pub const UNSUPPORTED: &str = "Unsupported provider or operation.";

/// What the log keeps when a run is asked of a provider without an account.
pub const NEEDS_CREDENTIALS: &str =
    "The selected provider needs credentials for this deployment or tenant.";

/// The largest count of calls a plan may name.
pub const LARGEST_COUNT: u64 = 2_147_483_646;

/// A provider a module may call, with the offers of its manifest.
#[derive(Clone)]
pub struct ProviderClient {
    provider: Arc<dyn ResearchProvider>,
    offers: Vec<Offer>,
    answers_configured: bool,
    takes_an_account: bool,
}

impl std::fmt::Debug for ProviderClient {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let keys: Vec<&str> = self.offers.iter().map(|offer| offer.key.as_str()).collect();
        formatter
            .debug_struct("ProviderClient")
            .field("offers", &keys)
            .finish_non_exhaustive()
    }
}

impl ProviderClient {
    /// The client of a provider, with what its manifest offers within this contract.
    #[must_use]
    pub fn new(provider: Arc<dyn ResearchProvider>, manifest: &Manifest) -> Self {
        let contract = <dyn ResearchProvider as Contract>::CONTRACT;
        let filled = manifest
            .provides
            .iter()
            .filter(|one| one.contract == contract);
        let offers = filled.flat_map(|one| one.offers.iter().cloned()).collect();
        Self {
            provider,
            offers,
            answers_configured: manifest.answers_configured,
            takes_an_account: !manifest.credentials.fields.is_empty(),
        }
    }

    /// The offer with this capability key. A name every object has, such as `constructor`, is no offer.
    #[must_use]
    pub fn offer(&self, operation: &str) -> Option<&Offer> {
        self.offers.iter().find(|offer| offer.key == operation)
    }

    /// Whether a person may read why a run of this offer failed. The words of a provider can hold the credentials it was
    /// given or a request somebody pays for, so only a free offer of a provider that takes no account speaks for itself.
    #[must_use]
    pub fn may_tell_why(&self, operation: &str) -> bool {
        let offer = self.offer(operation);
        !self.takes_an_account && offer.is_some_and(|offer| offer.metering == Metering::Free)
    }

    /// Asks the provider to check the input and say how many supplier calls the run will use, then refuses a required
    /// field left empty. A provider's own sentence comes first, as the old one did. The provider sees the project's
    /// domain, market and language, and nothing of the workspace.
    pub async fn plan(&self, call: &Call, request: RunRequest) -> Answer<Plan> {
        let Some(offer) = self.offer(&request.operation) else {
            let log = format!("no offer {}", request.operation);
            return Err(CallError::permanent("unknown_operation", log).person(UNKNOWN_OPERATION));
        };
        let metering = offer.metering;
        let fields_checked = check_input(offer, &request.input);
        let mut bare = call.clone();
        bare.workspace = None;
        bare.connection = None;
        let plan = self.provider.plan(&bare, request).await?;
        fields_checked?;
        checked_plan(plan, metering)
    }

    /// Runs the request, when the account is enough. `connected` is what the host decided from the credentials. A
    /// run error keeps its sentence for a person only where [`Self::may_tell_why`] says so. Without one the module shows
    /// its own.
    pub async fn run(
        &self,
        call: &Call,
        request: RunRequest,
        connected: bool,
    ) -> Answer<RunResult> {
        if self.offer(&request.operation).is_none() {
            return Err(CallError::permanent("unsupported", UNSUPPORTED));
        }
        self.ready(call, connected).await?;
        let tells_why = self.may_tell_why(&request.operation);
        let answer = self.provider.run(call, request).await;
        let result = answer.map_err(|error| if tells_why { error } else { log_only(error) })?;
        checked_result(result)
    }

    /// Runs the request over pages the caller serves, with the same checks as a run.
    pub async fn run_served(
        &self,
        call: &Call,
        request: ServedRun,
        connected: bool,
    ) -> Answer<RunResult> {
        if self.offer(&request.run.operation).is_none() {
            return Err(CallError::permanent("unsupported", UNSUPPORTED));
        }
        self.ready(call, connected).await?;
        let result = self
            .provider
            .run_served(call, request)
            .await
            .map_err(log_only)?;
        checked_result(result)
    }

    async fn ready(&self, call: &Call, connected: bool) -> Answer<()> {
        let says_yes = if connected && self.answers_configured {
            self.provider.configured(call, Nothing {}).await?
        } else {
            connected
        };
        if says_yes {
            return Ok(());
        }
        Err(CallError::halt("not_configured", NEEDS_CREDENTIALS))
    }
}

/// A provider that has an overview of keywords, with the account of the operator.
#[derive(Clone)]
pub struct KeywordSupplier(Arc<dyn ResearchProvider>);

impl std::fmt::Debug for KeywordSupplier {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("KeywordSupplier")
            .finish_non_exhaustive()
    }
}

impl KeywordSupplier {
    /// The provider, if it has an overview. It is asked for no keyword, so nobody is called.
    pub async fn of(provider: Arc<dyn ResearchProvider>, call: &Call) -> Option<Self> {
        let nothing = KeywordOverviewRequest {
            keywords: Vec::new(),
            market: String::new(),
            language: String::new(),
        };
        let refused = provider.keyword_overview(call, nothing).await;
        let has_one = refused.is_err_and(|error| error.code == "invalid_input");
        has_one.then_some(Self(provider))
    }

    /// Figures for one to ten keywords of at most 80 characters, each trimmed.
    pub async fn overview(
        &self,
        call: &Call,
        request: KeywordOverviewRequest,
    ) -> Answer<KeywordOverview> {
        let request = request.checked()?;
        let answer = self.0.keyword_overview(call, request).await;
        answer.map(without_zero_characters).map_err(log_only)
    }
}

/// Whether nobody filled a field in. A byte order mark is as empty as a space, as in the checks of the providers.
fn is_blank(value: Option<&Value>) -> bool {
    match value {
        None | Some(Value::Null) => true,
        Some(Value::String(text)) => text
            .chars()
            .all(|sign| sign.is_whitespace() || sign == '\u{feff}'),
        Some(_) => false,
    }
}

/// Refuses a required field left empty, naming its label. The provider checks the rest in its plan.
fn check_input(offer: &Offer, input: &Map<String, Value>) -> Answer<()> {
    let fields = &offer.fields.fields;
    let missing = fields
        .iter()
        .filter(|field| field.required)
        .find(|field| is_blank(input.get(&field.name)));
    let Some(field) = missing else {
        return Ok(());
    };
    let log = format!("{} is empty", field.name);
    let sentence = format!("{} must be filled in.", field.label);
    Err(CallError::permanent("invalid_input", log).person(sentence))
}

/// Holds a plan to the metering of its offer.
fn checked_plan(plan: Plan, metering: Metering) -> Answer<Plan> {
    let counts = metering != Metering::Free;
    let runs_fit = plan.metered_runs == u8::from(counts);
    let calls_fit = match (metering, plan.planned_calls) {
        (Metering::PerCall, Some(calls)) => {
            (1..=LARGEST_COUNT).contains(&calls) && plan.units == calls
        }
        (Metering::PerCall, None) | (_, Some(_)) => false,
        (_, None) => plan.units == u64::from(plan.metered_runs),
    };
    if runs_fit && calls_fit {
        return Ok(plan);
    }
    let log = format!("{plan:?} does not fit the metering {metering:?}");
    Err(CallError::permanent("invalid_plan", log).person(INVALID_COUNT))
}

/// A result as it may be kept. It is paid for, so a character the database refuses is replaced and not a reason to
/// refuse the run.
fn checked_result(result: RunResult) -> Answer<RunResult> {
    let result = without_zero_characters(result);
    if !result.evidence_holds() {
        let log = "the provider returned an invalid evidence reference";
        return Err(CallError::permanent("invalid_evidence", log));
    }
    within_size(&result, LARGEST_RESULT)?;
    Ok(result)
}

#[cfg(test)]
mod tests {
    use ever_pinler_core::contract::Failure;
    use ever_pinler_plugin_api::settings::Field;
    use serde_json::json;

    use super::*;

    #[test]
    fn a_plan_that_does_not_fit_its_metering_is_refused_with_the_old_sentence() {
        let fits = [
            (Plan::FREE, Metering::Free),
            (Plan::PER_RUN, Metering::PerRun),
            (Plan::per_call(1), Metering::PerCall),
            (Plan::per_call(LARGEST_COUNT), Metering::PerCall),
        ];
        for (plan, metering) in fits {
            assert_eq!(checked_plan(plan, metering), Ok(plan));
        }
        let wrong = [
            (Plan::per_call(0), Metering::PerCall),
            (Plan::per_call(LARGEST_COUNT + 1), Metering::PerCall),
            (Plan::PER_RUN, Metering::PerCall),
            (Plan::per_call(2), Metering::PerRun),
            (Plan::PER_RUN, Metering::Free),
            (Plan::FREE, Metering::PerRun),
            (
                Plan {
                    units: 3,
                    ..Plan::per_call(2)
                },
                Metering::PerCall,
            ),
        ];
        for (plan, metering) in wrong {
            let refused = checked_plan(plan, metering).expect_err("out of rule");
            assert_eq!(refused.kind, Failure::Permanent);
            assert_eq!(
                refused.person.as_deref(),
                Some(INVALID_COUNT),
                "{plan:?} {metering:?}"
            );
        }
    }

    #[test]
    fn a_required_field_left_empty_is_named_by_its_label() {
        let offer = Offer::new("measure", "Measure supplied samples.").fields(vec![
            Field::whole("samples", "Number of samples").required(),
            Field::text("term", "Research term").required(),
            Field::text("note", "Note"),
        ]);
        let full = json!({ "samples": 2, "term": "salons" });
        assert_eq!(
            check_input(&offer, full.as_object().expect("an object")),
            Ok(())
        );
        let blank = json!({ "samples": 2, "term": "  " });
        let refused =
            check_input(&offer, blank.as_object().expect("an object")).expect_err("blank");
        assert_eq!(
            refused.person.as_deref(),
            Some("Research term must be filled in.")
        );
        let none = json!({ "term": "salons", "samples": null });
        let refused = check_input(&offer, none.as_object().expect("an object")).expect_err("null");
        assert_eq!(
            refused.person.as_deref(),
            Some("Number of samples must be filled in.")
        );
    }

    #[test]
    fn a_result_with_evidence_it_does_not_have_is_refused() {
        let result: RunResult = serde_json::from_value(json!({
            "observations": [{ "kind": "rank", "label": "salons", "value": 3 }],
            "recommendations": [{ "title": "Look", "reason": "Here.", "evidence": [1] }],
        }))
        .expect("a result");
        let refused = checked_result(result).expect_err("no observation 1");
        assert_eq!(
            (refused.kind, &*refused.code),
            (Failure::Permanent, "invalid_evidence")
        );
        assert_eq!(refused.person, None);
    }

    #[test]
    fn a_zero_character_refuses_no_result() {
        let result = |zero: &str| -> RunResult {
            serde_json::from_value(json!({
                "observations": [{
                    "kind": "answer", "label": format!("Which{zero}salon?"), "value": format!("{zero}This one."),
                    "details": { format!("text{zero}"): [format!("a{zero}b")] },
                }],
                "recommendations": [],
            }))
            .expect("a result")
        };
        assert_eq!(checked_result(result("\0")), Ok(result("\u{fffd}")));
    }
}
