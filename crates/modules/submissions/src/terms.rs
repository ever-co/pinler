// SPDX-License-Identifier: Apache-2.0
//! What a destination asks of whoever enters and what it gives back, as its own pages say it: what a listing costs, who
//! may sign in, the badge or link back it wants, and what the link to the product is worth. The catalog keeps these
//! facts; nothing here is guessed, so a fact the pages do not give is null.

use ever_pinler_destination_api::{Backlink, EarnedStep, Launch, Plan, Playbook, SignIn};
use serde::Serialize;
use serde_json::json;
use utoipa::ToSchema;
use utoipa::openapi::schema::{Object, ObjectBuilder, SchemaType, Type};

use crate::views::words;

/// The schema of a word of a closed list, or null.
fn words_or_null(values: &[&str]) -> Object {
    let word = ObjectBuilder::new().schema_type(SchemaType::from_iter([Type::String, Type::Null]));
    let all = values.iter().map(|word| json!(word));
    let all = all.chain([serde_json::Value::Null]);
    word.enum_values(Some(all)).build()
}

fn backlink_rules() -> Object {
    words(&["always", "free-route", "optional", "asked", "no"])
}

fn backlink_kinds() -> Object {
    words_or_null(&["badge", "link", "either"])
}

fn backlink_places() -> Object {
    words_or_null(&["homepage", "footer", "any-page"])
}

fn link_kinds() -> Object {
    words_or_null(&["followed", "not-followed", "sponsored", "followed-if"])
}

fn launch_kinds() -> Object {
    words(&["date", "queue"])
}

fn step_kinds() -> Object {
    words(&["vote", "karma"])
}

/// One way into a destination, with its price.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
#[schema(as = DestinationPlan)]
pub(crate) struct PlanView {
    name: String,
    /// Zero for a free route. Null when the page gives none.
    #[schema(required = true)]
    price: Option<f64>,
    /// USD, EUR or GBP.
    #[schema(required = true)]
    currency: Option<String>,
    /// once, month, quarter or year.
    #[schema(required = true)]
    period: Option<String>,
    /// The price is the lowest of several.
    from: bool,
    /// What the link to the product is worth on this plan. Null when it is that of every plan, or not known.
    #[schema(schema_with = link_kinds, required = true)]
    link_kind: Option<String>,
}

impl From<&Plan> for PlanView {
    fn from(plan: &Plan) -> Self {
        Self {
            name: plan.name.clone(),
            price: plan.price,
            currency: plan.currency.clone(),
            period: plan.period.clone(),
            from: plan.from.unwrap_or_default(),
            link_kind: plan.link_kind.clone(),
        }
    }
}

/// How a person signs in on the site.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
#[schema(as = DestinationSignIn)]
pub(crate) struct SignInView {
    /// The form opens only after a sign-in.
    required: bool,
    /// The accounts the site takes, such as google or github. Empty when its page does not name them.
    providers: Vec<String>,
}

impl From<&SignIn> for SignInView {
    fn from(sign_in: &SignIn) -> Self {
        Self {
            required: sign_in.required,
            providers: sign_in.providers.clone().unwrap_or_default(),
        }
    }
}

/// The badge or link back the destination wants on the product's own site.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
#[schema(as = DestinationBacklink)]
pub(crate) struct BacklinkView {
    /// always, only on the free route, optional for something extra, asked for without being checked, or no.
    #[schema(schema_with = backlink_rules)]
    required: String,
    #[schema(schema_with = backlink_kinds, required = true)]
    kind: Option<String>,
    #[schema(schema_with = backlink_places, required = true)]
    r#where: Option<String>,
    /// After how many days the destination looks for it.
    #[schema(required = true)]
    check_after_days: Option<u32>,
}

impl From<&Backlink> for BacklinkView {
    fn from(backlink: &Backlink) -> Self {
        Self {
            required: backlink.required.clone(),
            kind: backlink.kind.clone(),
            r#where: backlink.r#where.clone(),
            check_after_days: backlink.check_after_days,
        }
    }
}

/// How a launch site gives its day.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
#[schema(as = DestinationLaunch)]
pub(crate) struct LaunchView {
    /// The person picks a date, or a queue gives it.
    #[schema(schema_with = launch_kinds)]
    kind: String,
    /// day or week: with whom the product competes.
    #[schema(required = true)]
    cohort: Option<String>,
}

impl From<&Launch> for LaunchView {
    fn from(launch: &Launch) -> Self {
        Self {
            kind: launch.kind.clone(),
            cohort: launch.cohort.clone(),
        }
    }
}

/// Something the maker has to do on the site first.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
#[schema(as = DestinationStep)]
pub(crate) struct StepView {
    #[schema(schema_with = step_kinds)]
    kind: String,
    count: u32,
}

impl From<&EarnedStep> for StepView {
    fn from(step: &EarnedStep) -> Self {
        Self {
            kind: step.kind.clone(),
            count: step.count,
        }
    }
}

/// What a destination asks and what it gives back.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
#[schema(as = DestinationTerms)]
pub(crate) struct TermsView {
    /// Who runs the destination, and so who is paid for a plan. Null when the catalog does not name them.
    #[schema(required = true)]
    operator: Option<String>,
    /// The ways in with their prices. Empty when its pages give none.
    plans: Vec<PlanView>,
    /// Null when nobody read whether it asks for a sign-in.
    #[schema(required = true)]
    sign_in: Option<SignInView>,
    /// A bot check guards the form, so only a person can send it.
    bot_check: bool,
    /// The site of the form, when it lies on another site than the destination.
    #[schema(required = true)]
    form_host: Option<String>,
    /// Null when nobody read whether it asks for a badge or a link back.
    #[schema(required = true)]
    backlink: Option<BacklinkView>,
    /// What the link to the product is worth to search engines. Null when it is not known.
    #[schema(schema_with = link_kinds, required = true)]
    link_kind: Option<String>,
    #[schema(required = true)]
    launch: Option<LaunchView>,
    steps: Vec<StepView>,
}

impl TermsView {
    pub(crate) fn of(playbook: &Playbook) -> Self {
        let form = playbook.form.as_ref();
        let operator = playbook.operator.as_ref();
        Self {
            operator: operator.map(|operator| operator.name.clone()),
            plans: views(playbook.plans.as_deref()),
            sign_in: playbook.sign_in.as_ref().map(SignInView::from),
            bot_check: form.and_then(|form| form.bot_check).unwrap_or_default(),
            form_host: form.and_then(|form| form.host.clone()),
            backlink: playbook.backlink.as_ref().map(BacklinkView::from),
            link_kind: playbook.link_kind.clone(),
            launch: playbook.launch.as_ref().map(LaunchView::from),
            steps: views(playbook.steps.as_deref()),
        }
    }
}

/// The plan of a destination by its name.
pub(crate) fn plan_named<'a>(playbook: &'a Playbook, name: &str) -> Option<&'a Plan> {
    let mut plans = playbook.plans.as_deref().unwrap_or_default().iter();
    plans.find(|plan| plan.name == name)
}

/// The views of some facts of a playbook, none when it gives none.
pub(crate) fn views<'a, One, View: From<&'a One>>(all: Option<&'a [One]>) -> Vec<View> {
    all.unwrap_or_default().iter().map(View::from).collect()
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::{Playbook, TermsView};

    fn playbook(facts: &serde_json::Value) -> Playbook {
        let mut file = json!({
            "schemaVersion": 1, "revision": 1, "id": "platform:launchpad", "kind": "launch-platform",
            "name": "Launchpad", "url": "https://launchpad.example.com", "topics": [], "accepts": ["web-app"],
            "method": "web-form", "automation": "prepared", "eligibility": [], "requires": [],
            "policy": { "generatedText": "allowed" }, "cost": "freemium", "staleAfterDays": 60
        });
        let members = file.as_object_mut().expect("an object");
        members.extend(facts.as_object().cloned().unwrap_or_default());
        serde_json::from_value(file).expect("a playbook")
    }

    #[test]
    fn what_a_destination_asks_and_gives_is_told_as_its_playbook_keeps_it() {
        let terms = TermsView::of(&playbook(&json!({
            "operator": { "id": "bright-listings", "name": "Bright Listings" },
            "form": { "url": "https://forms.example.net/launch", "host": "forms.example.net", "botCheck": true },
            "plans": [
                { "name": "Free", "price": 0 },
                { "name": "Fast lane", "price": 19, "currency": "USD", "period": "once", "from": true, "linkKind": "followed" }
            ],
            "signIn": { "required": true, "providers": ["google"] },
            "backlink": { "required": "free-route", "kind": "badge", "where": "homepage", "checkAfterDays": 3 },
            "linkKind": "followed-if",
            "launch": { "kind": "queue", "cohort": "week" },
            "steps": [{ "kind": "vote", "count": 3 }]
        })));
        let expected = json!({
            "operator": "Bright Listings",
            "plans": [
                { "name": "Free", "price": 0.0, "currency": null, "period": null, "from": false, "linkKind": null },
                { "name": "Fast lane", "price": 19.0, "currency": "USD", "period": "once", "from": true, "linkKind": "followed" }
            ],
            "signIn": { "required": true, "providers": ["google"] },
            "botCheck": true,
            "formHost": "forms.example.net",
            "backlink": { "required": "free-route", "kind": "badge", "where": "homepage", "checkAfterDays": 3 },
            "linkKind": "followed-if",
            "launch": { "kind": "queue", "cohort": "week" },
            "steps": [{ "kind": "vote", "count": 3 }]
        });
        assert_eq!(serde_json::to_value(terms).expect("JSON"), expected);
    }

    #[test]
    fn a_fact_nobody_read_is_null() {
        let terms = TermsView::of(&playbook(&json!({})));
        let expected = json!({
            "operator": null, "plans": [], "signIn": null, "botCheck": false, "formHost": null, "backlink": null,
            "linkKind": null, "launch": null, "steps": []
        });
        assert_eq!(serde_json::to_value(terms).expect("JSON"), expected);
    }
}
