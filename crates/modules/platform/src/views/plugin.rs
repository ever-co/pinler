// SPDX-License-Identifier: Apache-2.0
//! A plugin with its two forms: the settings, and the account it works with.

use std::collections::BTreeMap;

use ever_pinler_module_api::{AccountView, MoreAccountView, PartView};
use ever_pinler_plugin_api::manifest::Manifest;
use ever_pinler_plugin_api::settings::{Choice, Choices, CredentialField, Field, FieldKind};
use serde::Serialize;
use serde_json::{Map, Value};
use time::OffsetDateTime;
use utoipa::ToSchema;
use utoipa::openapi::schema::{AdditionalProperties, ObjectBuilder, SchemaType, Type};
use utoipa::openapi::{RefOr, Schema};

use crate::checks::{CheckState, Model as Check};
use crate::views::part::{LockView, PhaseView};

/// What the field of a form takes.
#[derive(Debug, Clone, Copy, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
#[schema(as = FieldType)]
pub(crate) enum FieldType {
    Text,
    Textarea,
    Number,
    Switch,
    Select,
}

/// One choice of a select.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[schema(as = Choice)]
pub(crate) struct ChoiceView {
    value: String,
    label: String,
}

impl From<&Choice> for ChoiceView {
    fn from(choice: &Choice) -> Self {
        Self {
            value: choice.value.clone(),
            label: choice.label.clone(),
        }
    }
}

/// One field of a form.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
#[schema(as = FormField)]
pub(crate) struct FormField {
    name: String,
    label: String,
    #[serde(rename = "type")]
    kind: FieldType,
    /// Whether it must be filled in.
    required: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schema(nullable = false)]
    placeholder: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schema(nullable = false)]
    help: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schema(nullable = false)]
    max_length: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schema(nullable = false)]
    minimum: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schema(nullable = false)]
    maximum: Option<f64>,
    /// Whether a number must be whole.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schema(nullable = false)]
    whole: Option<bool>,
    /// For a select.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schema(nullable = false)]
    choices: Option<Vec<ChoiceView>>,
}

impl From<&Field> for FormField {
    fn from(field: &Field) -> Self {
        let plain = |kind| Self {
            name: field.name.clone(),
            label: field.label.clone(),
            kind,
            required: field.required,
            placeholder: field.placeholder.clone(),
            help: field.help.clone(),
            max_length: None,
            minimum: None,
            maximum: None,
            whole: None,
            choices: None,
        };
        match &field.kind {
            FieldKind::Text { max_length } => Self {
                max_length: *max_length,
                ..plain(FieldType::Text)
            },
            FieldKind::Textarea { max_length } => Self {
                max_length: *max_length,
                ..plain(FieldType::Textarea)
            },
            FieldKind::Number {
                minimum,
                maximum,
                whole,
            } => Self {
                minimum: *minimum,
                maximum: *maximum,
                whole: Some(*whole),
                ..plain(FieldType::Number)
            },
            FieldKind::Switch => plain(FieldType::Switch),
            FieldKind::Select { choices } => Self {
                choices: Some(choices_of(choices)),
                ..plain(FieldType::Select)
            },
        }
    }
}

/// The choices of a select. This host keeps no lists of its own yet, so one a field asks it for is empty.
fn choices_of(choices: &Choices) -> Vec<ChoiceView> {
    match choices {
        Choices::Fixed(fixed) => fixed.iter().map(ChoiceView::from).collect(),
        Choices::FromHost(_) => Vec::new(),
    }
}

/// One credential of an account.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[schema(as = AccountField)]
pub(crate) struct AccountField {
    name: String,
    label: String,
    /// A secret is never sent back.
    secret: bool,
    /// Whether an account is incomplete without it.
    required: bool,
}

impl From<&CredentialField> for AccountField {
    fn from(field: &CredentialField) -> Self {
        Self {
            name: field.name.clone(),
            label: field.label.clone(),
            secret: field.secret,
            required: field.required,
        }
    }
}

/// The credentials a workspace can save.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
#[schema(as = AccountForm)]
pub(crate) struct AccountForm {
    fields: Vec<AccountField>,
    /// Sets of fields that are each enough beside the required ones.
    any_of: Vec<Vec<String>>,
}

impl AccountForm {
    fn of(manifest: &Manifest) -> Self {
        let credentials = &manifest.credentials;
        Self {
            fields: credentials.fields.iter().map(AccountField::from).collect(),
            any_of: credentials.any_of.clone(),
        }
    }
}

/// The account a workspace saved, without its secrets.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
#[schema(as = Account)]
pub(crate) struct SavedAccount {
    /// The names of the fields that have a value.
    filled: Vec<String>,
    /// The values that are no secret.
    shown: BTreeMap<String, String>,
    #[serde(with = "time::serde::rfc3339")]
    saved_at: OffsetDateTime,
}

/// An account a workspace saved beside the first one, without its secrets.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
#[schema(as = MoreAccount)]
pub(crate) struct SavedMoreAccount {
    /// The id a module names it by.
    id: String,
    /// What a person recognises it by.
    label: String,
    account: SavedAccount,
}

impl From<&MoreAccountView> for SavedMoreAccount {
    fn from(more: &MoreAccountView) -> Self {
        Self {
            id: more.id.to_string(),
            label: more.label.clone(),
            account: SavedAccount::from(&more.account),
        }
    }
}

impl From<&AccountView> for SavedAccount {
    fn from(account: &AccountView) -> Self {
        Self {
            filled: account.filled.clone(),
            shown: account.shown.clone(),
            saved_at: account.saved_at,
        }
    }
}

/// What the check of the last change found.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[schema(as = SettingsCheck)]
pub(crate) struct CheckView {
    #[schema(inline)]
    state: CheckStateView,
    /// What is wrong when it failed, or a sentence about the account.
    #[schema(required)]
    message: Option<String>,
}

#[derive(Debug, Clone, Copy, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub(crate) enum CheckStateView {
    Waiting,
    Passed,
    Failed,
}

impl From<&Check> for CheckView {
    fn from(check: &Check) -> Self {
        let state = match check.state {
            CheckState::Waiting => CheckStateView::Waiting,
            CheckState::Passed => CheckStateView::Passed,
            CheckState::Failed => CheckStateView::Failed,
        };
        Self {
            state,
            message: check.message.clone(),
        }
    }
}

impl CheckView {
    /// The message may name the account.
    fn without_message(check: &Check) -> Self {
        Self {
            message: None,
            ..Self::from(check)
        }
    }
}

/// A plugin as a workspace sees it. Only an owner reads the forms, the settings and the account.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
#[schema(as = Plugin)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "each is a fact of its own that a page shows"
)]
pub(crate) struct PluginView {
    id: String,
    /// Its name for people.
    title: String,
    /// What it does, in a sentence.
    summary: String,
    version: String,
    phase: PhaseView,
    /// Whether it is on for this workspace.
    on: bool,
    /// Why it cannot be switched off. Null: it can.
    #[schema(required)]
    lock: Option<LockView>,
    /// Whether it only pretends.
    fake: bool,
    /// Whether it has everything it needs.
    configured: bool,
    settings_form: Vec<FormField>,
    /// The values, with the defaults where nothing was chosen.
    #[schema(schema_with = settings_schema)]
    settings: Map<String, Value>,
    /// Null: it takes no account of a workspace.
    #[schema(required)]
    account_form: Option<AccountForm>,
    /// Null: the workspace saved none.
    #[schema(required)]
    account: Option<SavedAccount>,
    /// The accounts the workspace saved beside the first one, in the order they were saved. Owners only.
    more_accounts: Vec<SavedMoreAccount>,
    /// Whether it works with the account of the operator.
    uses_operators_account: bool,
    /// Null: there is nothing to check.
    #[schema(required)]
    check: Option<CheckView>,
}

/// Settings are texts, numbers and switches.
pub(crate) fn settings_schema() -> RefOr<Schema> {
    map_of([Type::String, Type::Number, Type::Boolean, Type::Null])
}

/// An object whose members have any name and one of these types.
pub(crate) fn map_of(types: impl IntoIterator<Item = Type>) -> RefOr<Schema> {
    let types: Vec<Type> = types.into_iter().collect();
    let value = ObjectBuilder::new().schema_type(SchemaType::from_iter(types));
    let object = ObjectBuilder::new()
        .schema_type(Type::Object)
        .additional_properties(Some(AdditionalProperties::from(RefOr::from(value.build()))));
    object.build().into()
}

impl PluginView {
    /// What an owner reads.
    pub(crate) fn for_owner(part: &PartView, check: Option<&Check>) -> Self {
        let manifest = &part.manifest;
        let fields = manifest.settings.fields.iter();
        Self {
            settings_form: fields.map(FormField::from).collect(),
            settings: part.settings.clone(),
            account_form: part.takes_account.then(|| AccountForm::of(manifest)),
            account: part.account.as_ref().map(SavedAccount::from),
            more_accounts: part
                .more_accounts
                .iter()
                .map(SavedMoreAccount::from)
                .collect(),
            check: check.map(CheckView::from),
            ..Self::for_everybody(part, check)
        }
    }

    /// What everybody in the workspace reads. An address or a user name is the business of the owners.
    pub(crate) fn for_everybody(part: &PartView, check: Option<&Check>) -> Self {
        let manifest = &part.manifest;
        Self {
            id: manifest.id.to_string(),
            title: manifest.title.clone(),
            summary: manifest.summary.clone(),
            version: manifest.version.to_string(),
            phase: manifest.phase.into(),
            on: part.on,
            lock: LockView::of(part),
            fake: manifest.fake,
            configured: part.configured,
            settings_form: Vec::new(),
            settings: Map::new(),
            account_form: None,
            account: None,
            more_accounts: Vec::new(),
            uses_operators_account: part.uses_operators_account,
            check: check.map(CheckView::without_message),
        }
    }
}
