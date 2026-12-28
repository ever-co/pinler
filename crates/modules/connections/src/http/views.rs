// SPDX-License-Identifier: Apache-2.0
//! What the operations answer and take. The list and the settings keep the shape of the old provider list, every member
//! of it, with a few members beside them.

use std::collections::BTreeMap;

use ever_pinler_connections_api::AccountState;
use ever_pinler_module_api::PartView;
use ever_pinler_page_rule_api::OPT_IN_LIST;
use ever_pinler_research_provider_api::old_shape::old_provider;
use serde::{Deserialize, Serialize};
use serde_json::Number;
use time::OffsetDateTime;
use utoipa::openapi::schema::{AdditionalProperties, ObjectBuilder, SchemaType, Type};
use utoipa::openapi::{RefOr, Schema};
use utoipa::{IntoParams, ToSchema};

use crate::accounts::Kind;

/// The provider in the address.
#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Path)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ProviderPath {
    /// Provider identifier from the tenant catalog.
    #[param(min_length = 1, max_length = 96, pattern = "^[a-z0-9][a-z0-9.-]*$")]
    pub(crate) provider_id: String,
}

/// A value of the account of a provider.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
#[schema(as = ConnectionsCredentialField)]
pub(crate) struct CredentialFieldView {
    name: String,
    label: String,
    /// Whether it is a secret, which is written and never read back.
    secret: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schema(nullable = false)]
    required: Option<bool>,
}

impl CredentialFieldView {
    pub(crate) fn name(&self) -> &str {
        &self.name
    }
}

/// What a field of a research form takes.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
#[schema(as = ConnectionsInputType)]
pub(crate) enum InputType {
    Text,
    Textarea,
    Number,
    Select,
    Switch,
}

/// A number that may have a fraction.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
#[schema(as = ConnectionsInputStep)]
pub(crate) enum InputStep {
    Any,
}

/// One field of the form of a research operation.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
#[schema(as = ConnectionsInputField)]
pub(crate) struct InputFieldView {
    name: String,
    label: String,
    #[serde(rename = "type")]
    kind: InputType,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schema(nullable = false)]
    required: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schema(nullable = false)]
    options: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schema(nullable = false)]
    placeholder: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schema(nullable = false)]
    step: Option<InputStep>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schema(nullable = false, value_type = Option<f64>)]
    min: Option<Number>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schema(nullable = false, value_type = Option<f64>)]
    max: Option<Number>,
}

/// How a metered operation counts.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "kebab-case")]
#[schema(as = ConnectionsMetering)]
pub(crate) enum Metering {
    /// Each planned call reserves one budget unit.
    PerCall,
}

/// A research operation of a provider.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
#[schema(as = ConnectionsOperation)]
pub(crate) struct OperationView {
    description: String,
    fields: Vec<InputFieldView>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schema(nullable = false)]
    metered: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schema(nullable = false)]
    metering: Option<Metering>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schema(nullable = false)]
    sample_fields: Option<Vec<String>>,
}

/// The part of the old list that comes from the manifest.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct OldProvider {
    id: String,
    name: String,
    capabilities: Vec<String>,
    credential_fields: Vec<CredentialFieldView>,
    operations: BTreeMap<String, OperationView>,
}

/// A provider of the workspace: what it does, and whether it is on and has what it needs.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
#[schema(as = ConnectionsProvider)]
pub(crate) struct ProviderView {
    pub(crate) id: String,
    name: String,
    /// Whether it is on and has every value it needs, from the workspace or from the operator.
    configured: bool,
    /// The research operations it offers.
    capabilities: Vec<String>,
    enabled: bool,
    credential_fields: Vec<CredentialFieldView>,
    operations: BTreeMap<String, OperationView>,
    /// What it is for.
    pub(crate) kind: Kind,
    /// What it does, in a sentence.
    summary: String,
}

impl ProviderView {
    /// The provider of a part. A form that asks for the page rules to choose from shows `opt_in_rules`. A manifest the old
    /// shape cannot hold reads as a provider without operations.
    pub(crate) fn of(part: &PartView, kind: Kind, opt_in_rules: &[String]) -> Self {
        let manifest = &part.manifest;
        let configured = part.on && part.configured;
        let host_list = |list: &str| match list {
            OPT_IN_LIST => opt_in_rules.to_vec(),
            _ => Vec::new(),
        };
        let old = old_provider(manifest, configured, &host_list);
        let read: Option<OldProvider> = serde_json::from_value(old).ok();
        let fallback = || OldProvider {
            id: manifest.saved_id().to_owned(),
            name: manifest.title.clone(),
            capabilities: Vec::new(),
            credential_fields: Vec::new(),
            operations: BTreeMap::new(),
        };
        let old = read.unwrap_or_else(fallback);
        Self {
            id: old.id,
            name: old.name,
            configured,
            capabilities: old.capabilities,
            enabled: part.on,
            credential_fields: old.credential_fields,
            operations: old.operations,
            kind,
            summary: manifest.summary.clone(),
        }
    }

    pub(crate) fn credential_fields(&self) -> &[CredentialFieldView] {
        &self.credential_fields
    }
}

/// What the last check of the workspace's own account found.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
#[schema(as = ConnectionsCheckState)]
pub(crate) enum CheckState {
    /// The workspace saved no account.
    None,
    /// Nobody checked it since it was saved.
    Unchecked,
    /// The service took it.
    Works,
    /// The service refused it.
    Refused,
    /// The provider is off.
    Off,
}

impl From<AccountState> for CheckState {
    fn from(state: AccountState) -> Self {
        match state {
            AccountState::Works => Self::Works,
            AccountState::Refused => Self::Refused,
            AccountState::Unchecked => Self::Unchecked,
            AccountState::Off => Self::Off,
        }
    }
}

/// The account of the workspace as its last check left it.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
#[schema(as = ConnectionsCheck)]
pub(crate) struct CheckView {
    pub(crate) state: CheckState,
    /// Why the service refused it.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schema(nullable = false)]
    pub(crate) sentence: Option<String>,
}

/// The settings of a provider for the workspace. A secret value is never part of it.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "the members of the old settings"
)]
#[serde(rename_all = "camelCase")]
#[schema(as = ConnectionsProviderSettings)]
pub(crate) struct SettingsView {
    pub(crate) provider_id: String,
    pub(crate) enabled: bool,
    pub(crate) configured: bool,
    /// What it still needs beside its keys, in a sentence. Left out when nothing is missing or a field is empty.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schema(nullable = false)]
    pub(crate) lacks: Option<String>,
    #[serde(with = "ever_pinler_core::moment::option")]
    #[schema(value_type = Option<String>, format = DateTime, required = true)]
    pub(crate) configured_at: Option<OffsetDateTime>,
    pub(crate) credential_fields: Vec<CredentialFieldView>,
    /// The names of the values the workspace saved.
    pub(crate) stored_keys: Vec<String>,
    /// The saved values that are no secret.
    pub(crate) values: BTreeMap<String, String>,
    /// Whether keys can be kept: the installation has a key to seal them with.
    pub(crate) storage_available: bool,
    /// Whether the provider is connected by a sign-in at its service.
    pub(crate) oauth_available: bool,
    /// Whether the workspace can save keys of its own. Where the operator set the provider up for everybody, it cannot.
    pub(crate) takes_account: bool,
    /// Whether it works with the keys of the operator, because the workspace saved none.
    pub(crate) uses_operators_account: bool,
    pub(crate) check: CheckView,
}

/// A change of the settings of a provider.
#[derive(Debug, Clone, Default, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
#[schema(as = ConnectionsProviderPatch, min_properties = 1)]
pub(crate) struct ProviderPatch {
    #[schema(nullable = false)]
    pub(crate) enabled: Option<bool>,
    /// Only manifest credential fields are accepted. Null removes a stored field. Values marked secret are write-only.
    #[schema(schema_with = credentials_schema)]
    pub(crate) credentials: Option<BTreeMap<String, Option<String>>>,
}

/// Texts or nulls by name. The handler checks names and values, so a wrong one is refused with the old sentence.
fn credentials_schema() -> RefOr<Schema> {
    let value = ObjectBuilder::new().schema_type(SchemaType::from_iter([Type::String, Type::Null]));
    let value = AdditionalProperties::from(RefOr::from(Schema::Object(value.build())));
    let description = "Only manifest credential fields are accepted. Null removes a stored field. Values marked secret are write-only.";
    let object = ObjectBuilder::new()
        .schema_type(Type::Object)
        .description(Some(description))
        .additional_properties(Some(value));
    object.build().into()
}
