// SPDX-License-Identifier: Apache-2.0
//! Connections: what a workspace fills in for a service, such as the address of the server it runs itself. Each field
//! is checked before anything is kept, and the address of a server a person names must be a public origin over https
//! (`own_origin_problems`), so no call reaches an address that did not pass. Nothing calls the service while it is
//! saved. Its keys are sealed for the workspace with the service inside the seal: no read shows them, and only a run of
//! a tool of that service gets them, opened, for the runner.

pub(crate) mod table;

use std::collections::BTreeMap;

use ever_pinler_catalog_api::{
    AccessField, FieldFormat, Provider, own_origin, own_origin_problems,
};
use ever_pinler_core::id::WorkspaceId;
use ever_pinler_core::problem::{FieldProblem, Problem};
use ever_pinler_core::scope::TenantScope;
use ever_pinler_core::secret::Secret;
use ever_pinler_db::{DbErr, TenantTxn};
use ever_pinler_module_api::ModuleContext;
use ever_pinler_tool_runner_api::Keys;
use ever_pinler_vault::{Sealed, SealedFor, Vault, VaultError};
use sea_orm::ActiveValue::Set;
use sea_orm::entity::prelude::*;
use sea_orm::sea_query::OnConflict;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::search::is_keyless;
use table::{ActiveModel, Column, Entity, Model};

/// The longest value of a field.
const LONGEST_VALUE: usize = 2_000;
/// What a key a service cannot do without is told when it is missing.
const KEY_NEEDED: &str = "is a key this service needs: fill it in";
/// It is part of every seal of keys, so it never changes.
const KEYS_PURPOSE: &str = "toolbox.connection-keys";

/// What is inside the seal. The service is in it, so keys copied to the row of another service open for nobody.
#[derive(Serialize, Deserialize)]
struct Sealing {
    service: String,
    keys: BTreeMap<String, String>,
}

/// The connections of one workspace, by the id of the service.
#[derive(Debug, Clone, Default)]
pub(crate) struct Connected(BTreeMap<String, Connection>);

/// One connection as a run uses it: the fields that are not secret, and the keys, opened.
#[derive(Debug, Clone, Default)]
pub(crate) struct Connection {
    open: Map<String, Value>,
    keys: Keys,
}

impl Connected {
    /// The connections of these rows, with their keys opened by `keys`.
    pub(crate) fn of(rows: impl IntoIterator<Item = Model>, keys: impl Fn(&Model) -> Keys) -> Self {
        let connections = rows.into_iter().map(|row| {
            let connection = Connection {
                open: row.open.as_object().cloned().unwrap_or_default(),
                keys: keys(&row),
            };
            (row.service, connection)
        });
        Self(connections.collect())
    }

    /// The fields that are not secret of the connection to a service, for the runner.
    pub(crate) fn open_of(&self, service: &str) -> Map<String, Value> {
        let connection = self.0.get(service);
        connection.map_or_default(|one| one.open.clone())
    }

    /// The keys of the connection to a service, for the runner of a tool of that service only.
    pub(crate) fn keys_of(&self, service: &str) -> Keys {
        let connection = self.0.get(service);
        connection.map_or_default(|one| one.keys.clone())
    }

    /// Whether the workspace can run tools of the service now: whatever must be filled in is, and it needs no key or
    /// has every key it needs.
    pub(crate) fn can_run(&self, provider: &Provider) -> bool {
        let connection = self.0.get(&provider.id);
        if needs_connection(provider) && connection.is_none() {
            return false;
        }
        if is_keyless(provider) {
            return true;
        }
        let Some(connection) = connection else {
            return false;
        };
        let fields = &provider.access.fields;
        let mut needed = fields
            .iter()
            .filter(|field| field.secret && !field.optional);
        !fields.is_empty() && needed.all(|field| connection.keys.get(&field.id).is_some())
    }
}

/// Whether the service needs a field filled in that is no key, such as the address of its server.
pub(crate) fn needs_connection(provider: &Provider) -> bool {
    let mut fields = provider.access.fields.iter();
    fields.any(|field| !field.secret && !field.optional && field.default.is_none())
}

/// Whether a connection without a key lets the service be called: it has fields, and every key among them may stay
/// empty.
pub(crate) fn needs_no_key(provider: &Provider) -> bool {
    let fields = &provider.access.fields;
    let mut keys = fields.iter().filter(|field| field.secret);
    !fields.is_empty() && keys.all(|field| field.optional)
}

/// The fields of a connection, checked: those that are not secret, and the keys.
#[derive(Debug)]
pub(crate) struct Checked {
    pub(crate) open: Map<String, Value>,
    pub(crate) keys: Keys,
}

/// The fields to keep for a connection, checked, or every problem with them. The address of a server comes back as its
/// origin, such as `https://social.example`. A key left out stays as `kept` has it, and `null` takes it away; a problem
/// with a key never repeats it.
pub(crate) fn checked_fields(
    provider: &Provider,
    given: &Map<String, Value>,
    kept: &Keys,
) -> Result<Checked, Problem> {
    let mut problems = Vec::new();
    let known = |name: &String| provider.access.fields.iter().any(|field| &field.id == name);
    for name in given.keys().filter(|name| !known(name)) {
        problems.push(at(name, "There is no such field."));
    }
    let mut open = Map::new();
    let mut keys = Vec::new();
    for field in &provider.access.fields {
        let text = match given.get(&field.id) {
            None | Some(Value::Null) => None,
            Some(Value::String(text)) => Some(text.trim()).filter(|text| !text.is_empty()),
            Some(_) => {
                problems.push(at(&field.id, "must be text"));
                continue;
            }
        };
        if field.secret {
            let is_left_out = !given.contains_key(&field.id);
            let before = kept.get(&field.id).filter(|_| is_left_out);
            match key_of(field, text, before) {
                Some(Ok(key)) => keys.push((field.id.clone(), key)),
                Some(Err(problem)) => problems.push(at(&field.id, problem)),
                None => {}
            }
            continue;
        }
        let Some(text) = text.map(str::to_owned).or_else(|| field.default.clone()) else {
            if !field.optional {
                problems.push(at(&field.id, "must be filled in"));
            }
            continue;
        };
        match open_value(field, &text) {
            Ok(value) => {
                open.insert(field.id.clone(), Value::String(value));
            }
            Err(found) => problems.extend(found.iter().map(|one| at(&field.id, one))),
        }
    }
    if problems.is_empty() {
        let keys = keys.into_iter().collect();
        return Ok(Checked { open, keys });
    }
    Err(Problem::invalid(
        "Check the fields of the connection.",
        problems,
    ))
}

/// The key of a field: the one given, else the one kept when the field was left out. Nothing for a key that may stay
/// empty and is.
fn key_of(
    field: &AccessField,
    text: Option<&str>,
    before: Option<&Secret>,
) -> Option<Result<Secret, &'static str>> {
    match (text, before) {
        (Some(text), _) => {
            Some(key_problem(field, text).map_or_else(|| Ok(Secret::new(text)), Err))
        }
        (None, Some(key)) => Some(Ok(key.clone())),
        (None, None) if field.optional => None,
        (None, None) => Some(Err(KEY_NEEDED)),
    }
}

/// What is wrong with a key, without repeating it or how it should look.
fn key_problem(field: &AccessField, text: &str) -> Option<&'static str> {
    if text.chars().count() > LONGEST_VALUE {
        return Some("is too long");
    }
    if text.chars().any(char::is_control) {
        return Some("must be one line of text");
    }
    (!field.fits(text)).then_some("does not look like a key of this service")
}

/// The value as it is kept, or what is wrong with it.
fn open_value(field: &AccessField, text: &str) -> Result<String, Vec<String>> {
    let refused = |problem: &str| Err(vec![problem.to_owned()]);
    if text.chars().count() > LONGEST_VALUE {
        return refused("is too long");
    }
    if text.chars().any(char::is_control) {
        return refused("must be one line of text");
    }
    if !field.options.is_empty() && !field.options.iter().any(|option| option == text) {
        return refused("must be one of the values the service names");
    }
    if let Some(pattern) = field.pattern.as_deref().filter(|_| !field.fits(text)) {
        return refused(&format!("must look like {pattern}"));
    }
    match field.format {
        Some(FieldFormat::Origin) => {
            let problems = own_origin_problems(text).into_iter().map(str::to_owned);
            own_origin(text).ok_or_else(|| problems.collect())
        }
        Some(FieldFormat::Email) if !is_mail_address(text) => refused("must be a mail address"),
        Some(FieldFormat::Email) | None => Ok(text.to_owned()),
    }
}

fn is_mail_address(text: &str) -> bool {
    let Some((name, domain)) = text.split_once('@') else {
        return false;
    };
    !name.is_empty() && domain.contains('.') && !domain.contains('@') && !text.contains(' ')
}

fn at(name: &str, message: &str) -> FieldProblem {
    FieldProblem {
        path: format!("fields.{name}"),
        message: message.to_owned(),
    }
}

fn own(txn: &TenantTxn) -> Select<Entity> {
    let workspace = txn.scope().workspace().uuid();
    Entity::find().filter(Column::WorkspaceId.eq(workspace))
}

/// The connections of the workspace of the transaction.
pub(crate) async fn all(txn: &TenantTxn) -> Result<Vec<Model>, DbErr> {
    let mut found = own(txn).all(txn.conn()).await?;
    found.sort_by(|one, other| one.service.cmp(&other.service));
    Ok(found)
}

/// The connections of a workspace, for runs, with their keys opened. Keys that no longer open, because the operator
/// changed the sealing key, count as none.
pub(crate) async fn of_scope(cx: &ModuleContext, scope: &TenantScope) -> Result<Connected, DbErr> {
    let txn = cx.txn(scope).await?;
    let found = all(&txn).await?;
    txn.rollback().await?;
    let workspace = scope.workspace();
    let keys = |row: &Model| keys_of_row(cx.vault(), workspace, row).unwrap_or_default();
    Ok(Connected::of(found, keys))
}

/// The keys of a row, opened. None when it has none.
pub(crate) fn keys_of_row(
    vault: &dyn Vault,
    workspace: WorkspaceId,
    row: &Model,
) -> Result<Keys, VaultError> {
    let Some(sealed) = &row.sealed_keys else {
        return Ok(Keys::default());
    };
    let opened = vault.open(&keys_sealed_for(workspace), &Sealed(sealed.clone()))?;
    let sealing: Sealing =
        serde_json::from_str(opened.reveal()).map_err(|_| VaultError::DoesNotOpen)?;
    if sealing.service != row.service {
        return Err(VaultError::DoesNotOpen);
    }
    let keys = sealing.keys.into_iter();
    Ok(keys.map(|(field, key)| (field, Secret::new(key))).collect())
}

/// The keys of a connection to a service, sealed for the workspace. None when there is no key.
pub(crate) fn sealed_keys(
    vault: &dyn Vault,
    workspace: WorkspaceId,
    service: &str,
    keys: &Keys,
) -> Result<Option<Vec<u8>>, VaultError> {
    if keys.is_empty() {
        return Ok(None);
    }
    let keys = keys
        .iter()
        .map(|(field, key)| (field.to_owned(), key.reveal().to_owned()));
    let sealing = Sealing {
        service: service.to_owned(),
        keys: keys.collect(),
    };
    let text = serde_json::to_string(&sealing).map_err(|_| VaultError::NotSealed)?;
    let sealed = vault.seal(&keys_sealed_for(workspace), &Secret::new(text))?;
    Ok(Some(sealed.0))
}

/// What the keys of a workspace are sealed for.
pub(crate) const fn keys_sealed_for(workspace: WorkspaceId) -> SealedFor {
    SealedFor::workspace(workspace, KEYS_PURPOSE)
}

/// The connection of the workspace to one service.
pub(crate) async fn find(txn: &TenantTxn, service: &str) -> Result<Option<Model>, DbErr> {
    let found = own(txn).filter(Column::Service.eq(service));
    found.one(txn.conn()).await
}

/// Keeps a connection, in place of the one the workspace had to the service.
pub(crate) async fn save(txn: &TenantTxn, connection: Model) -> Result<(), DbErr> {
    let mut row = ActiveModel::from(connection);
    row.workspace_id = Set(txn.scope().workspace().uuid());
    let replace = OnConflict::columns([Column::WorkspaceId, Column::Service])
        .update_columns([
            Column::Open,
            Column::SealedKeys,
            Column::ChangedAt,
            Column::ChangedBy,
        ])
        .to_owned();
    Entity::insert(row)
        .on_conflict(replace)
        .exec_without_returning(txn.conn())
        .await
        .map(drop)
}

/// Removes the connection to a service. Whether there was one.
pub(crate) async fn remove(txn: &TenantTxn, service: &str) -> Result<bool, DbErr> {
    let workspace = txn.scope().workspace().uuid();
    let gone = Entity::delete_many()
        .filter(Column::WorkspaceId.eq(workspace))
        .filter(Column::Service.eq(service));
    Ok(gone.exec(txn.conn()).await?.rows_affected > 0)
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use ever_pinler_catalog_api::read_provider;
    use ever_pinler_core::env::Env;
    use ever_pinler_test_utils::{TEST_NOW, two_workspaces};
    use ever_pinler_vault::MasterKeyVault;

    use super::*;

    /// A key made up for the tests.
    const KEY: &str = "made-up-token-4821";

    const SERVICE: &str = "kind: provider
version: 1
id: social
title: Social
about: A network of many servers, each with the same API.
home: https://social.example
docs: https://social.example/docs
areas: [social]
origin: ${access.server}
access:
  way: key
  fields:
    - { id: server, label: Server address, secret: false, format: origin }
    - { id: region, label: Region, secret: false, optional: true, options: [eu, us] }
    - { id: apiToken, label: Access token, secret: true, optional: true }
  send: { header: Authorization, as: \"Bearer ${apiToken}\" }
terms: { resale: unclear, source: https://social.example/terms, checked: 2026-12-20 }
checked: 2026-12-20
";

    fn service() -> Provider {
        read_provider("providers/social/provider.yaml", SERVICE).expect("the file reads")
    }

    fn fields(value: Value) -> Map<String, Value> {
        serde_json::from_value(value).expect("an object")
    }

    fn vault() -> MasterKeyVault {
        let values = HashMap::from([("PINLER_CREDENTIALS_SECRET".to_owned(), "7a".repeat(32))]);
        let env = Env::from_source(values).declared(&MasterKeyVault::variables());
        MasterKeyVault::read(&env.expect("its variables")).expect("a key")
    }

    fn row(workspace: WorkspaceId, service: &str, sealed_keys: Option<Vec<u8>>) -> Model {
        Model {
            id: Uuid::nil(),
            workspace_id: workspace.uuid(),
            service: service.to_owned(),
            open: serde_json::json!({ "server": "https://social.example" }),
            sealed_keys,
            changed_by: "owner".to_owned(),
            changed_at: TEST_NOW,
        }
    }

    fn problems_of(given: Value) -> Vec<(String, String)> {
        let refused =
            checked_fields(&service(), &fields(given), &Keys::default()).expect_err("refused");
        let found = refused
            .errors
            .into_iter()
            .map(|one| (one.path, one.message));
        found.collect()
    }

    #[test]
    fn the_server_a_person_names_is_kept_as_its_origin() {
        let given = serde_json::json!({ "server": " https://Social.Example/ ", "region": "eu" });
        let kept = checked_fields(&service(), &fields(given), &Keys::default()).expect("kept");
        let expected = serde_json::json!({ "server": "https://social.example", "region": "eu" });
        assert_eq!(Value::Object(kept.open), expected);
        assert!(kept.keys.is_empty());
    }

    #[test]
    fn an_address_that_is_no_public_origin_is_refused_with_the_sentences_of_its_check() {
        for (server, sentence) in [
            ("http://social.example", "must start with https://"),
            (
                "https://10.0.0.1",
                "must be a host name, not an address in numbers",
            ),
            ("https://nas.lan", "must be a public host name"),
            (
                "https://social.example/api",
                "must be only the origin, such as https://social.example",
            ),
            (
                "https://me:secret@social.example",
                "may not hold a user or password",
            ),
        ] {
            let found = problems_of(serde_json::json!({ "server": server }));
            let expected = ("fields.server".to_owned(), sentence.to_owned());
            assert!(found.contains(&expected), "{server}: {found:?}");
        }
    }

    #[test]
    fn a_broken_key_an_unknown_field_and_a_missing_address_are_refused() {
        let found = problems_of(
            serde_json::json!({ "apiToken": "secret\ntoken", "colour": "red", "region": "mars" }),
        );
        let paths: Vec<&str> = found.iter().map(|(path, _)| path.as_str()).collect();
        assert_eq!(
            paths,
            [
                "fields.colour",
                "fields.server",
                "fields.region",
                "fields.apiToken"
            ]
        );
        assert!(
            found.contains(&(
                "fields.apiToken".to_owned(),
                "must be one line of text".to_owned()
            )),
            "{found:?}"
        );
        assert!(
            !format!("{found:?}").contains("secret"),
            "a key is never repeated"
        );
    }

    #[test]
    fn a_key_is_kept_apart_from_the_open_fields_and_one_left_out_stays() {
        let social = service();
        let given = serde_json::json!({ "server": "https://social.example", "apiToken": KEY });
        let checked = checked_fields(&social, &fields(given), &Keys::default()).expect("kept");
        assert_eq!(
            Value::Object(checked.open),
            serde_json::json!({ "server": "https://social.example" })
        );
        assert_eq!(checked.keys.get("apiToken").map(Secret::reveal), Some(KEY));
        assert!(
            !format!("{:?}", checked.keys).contains(KEY),
            "never printed"
        );

        let kept = Keys::default().with("apiToken", Secret::new(KEY));
        let left_out = serde_json::json!({ "server": "https://social.example" });
        let again = checked_fields(&social, &fields(left_out.clone()), &kept).expect("kept");
        assert_eq!(again.keys, kept, "a key left out stays");
        let taken = serde_json::json!({ "server": "https://social.example", "apiToken": null });
        let taken = checked_fields(&social, &fields(taken), &kept).expect("kept");
        assert!(taken.keys.is_empty(), "null takes it away");

        let mut needs_key = social;
        for field in &mut needs_key.access.fields {
            field.optional &= !field.secret;
        }
        let refused = checked_fields(&needs_key, &fields(left_out), &Keys::default());
        let refused = refused.expect_err("refused").errors;
        assert_eq!(refused[0].path, "fields.apiToken");
        assert_eq!(refused[0].message, KEY_NEEDED);
    }

    #[test]
    fn a_value_and_a_key_must_look_as_the_service_says() {
        let mut social = service();
        for field in &mut social.access.fields {
            let pattern = if field.secret {
                "^tok_"
            } else {
                "^https://social"
            };
            field.pattern = Some(pattern.to_owned());
        }
        let given = serde_json::json!({ "server": "https://other.example", "apiToken": KEY });
        let refused = checked_fields(&social, &fields(given), &Keys::default());
        let refused = refused.expect_err("refused").errors.into_iter();
        let found: Vec<(String, String)> = refused.map(|one| (one.path, one.message)).collect();
        let expected = [
            ("fields.server", "must look like ^https://social"),
            (
                "fields.apiToken",
                "does not look like a key of this service",
            ),
        ];
        let expected = expected.map(|(path, message)| (path.to_owned(), message.to_owned()));
        assert_eq!(found, expected);
        assert!(
            !format!("{found:?}").contains(KEY),
            "a key is never repeated"
        );
        let fitting =
            serde_json::json!({ "server": "https://social.example", "apiToken": "tok_made-up" });
        assert!(checked_fields(&social, &fields(fitting), &Keys::default()).is_ok());
    }

    #[test]
    fn sealed_keys_open_only_for_their_workspace_and_their_service() {
        let vault = vault();
        let [acme, birch] = two_workspaces();
        let keys = Keys::default().with("apiToken", Secret::new(KEY));
        let sealed = sealed_keys(&vault, acme.id, "social", &keys).expect("sealed");
        let sealed = sealed.expect("there is a key");
        assert!(
            !String::from_utf8_lossy(&sealed).contains(KEY),
            "sealed at rest"
        );
        let opened = keys_of_row(
            &vault,
            acme.id,
            &row(acme.id, "social", Some(sealed.clone())),
        );
        assert_eq!(opened.expect("opens"), keys);
        let other_service =
            keys_of_row(&vault, acme.id, &row(acme.id, "mail", Some(sealed.clone())));
        assert_eq!(other_service, Err(VaultError::DoesNotOpen));
        let other_workspace = keys_of_row(&vault, birch.id, &row(birch.id, "social", Some(sealed)));
        assert_eq!(other_workspace, Err(VaultError::DoesNotOpen));
        let none = sealed_keys(&vault, acme.id, "social", &Keys::default());
        assert_eq!(none, Ok(None), "no key, nothing sealed");
    }

    #[test]
    fn a_service_that_needs_a_key_runs_once_the_key_is_kept() {
        let mut needs_key = service();
        for field in &mut needs_key.access.fields {
            field.optional &= !field.secret;
        }
        let open = fields(serde_json::json!({ "server": "https://social.example" }));
        let without = Connection {
            open: open.clone(),
            keys: Keys::default(),
        };
        let connected = Connected(BTreeMap::from([("social".to_owned(), without)]));
        assert!(!connected.can_run(&needs_key));
        let keys = Keys::default().with("apiToken", Secret::new(KEY));
        let with = Connection {
            open,
            keys: keys.clone(),
        };
        let connected = Connected(BTreeMap::from([("social".to_owned(), with)]));
        assert!(connected.can_run(&needs_key));
        assert_eq!(connected.keys_of("social"), keys);
        assert!(connected.keys_of("mail").is_empty(), "only its own service");
    }

    #[test]
    fn a_service_on_a_named_server_runs_once_connected() {
        let social = service();
        assert!(needs_connection(&social));
        assert!(needs_no_key(&social));
        assert!(!Connected::default().can_run(&social));
        let open = fields(serde_json::json!({ "server": "https://social.example" }));
        let connection = Connection {
            open: open.clone(),
            keys: Keys::default(),
        };
        let connected = Connected(BTreeMap::from([("social".to_owned(), connection)]));
        assert!(connected.can_run(&social));
        assert_eq!(connected.open_of("social"), open);
    }
}
