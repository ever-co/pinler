// SPDX-License-Identifier: Apache-2.0
//! What the host hands a plugin. A plugin reaches the outside world through this handle and through nothing else, so
//! the same rules hold for a plugin in this program and for one that runs elsewhere.
//!
//! Every part of the handle is there only when it was granted. Asking for one that was not granted is an error the
//! plugin passes on with `?`.

use std::collections::BTreeMap;
use std::sync::Arc;

use ever_pinler_core::async_trait;
use ever_pinler_core::clock::Clock;
use ever_pinler_core::contract::{
    Answer, AnyContract, CallError, CallWorkspace, Contract, ContractRef,
};
use ever_pinler_core::env::DeclaredEnv;
use ever_pinler_core::id::EventId;
use ever_pinler_core::name::{EventType, PartId};
use ever_pinler_core::secret::Secret;
use schemars::JsonSchema;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use time::OffsetDateTime;

use crate::outbound::Outbound;
use crate::wire::Wires;

/// Small values a plugin keeps for itself, apart for every workspace.
#[async_trait]
pub trait KeyValue: Send + Sync {
    /// The value under a key.
    async fn get(&self, key: &str) -> Answer<Option<Value>>;
    /// Keeps a value, for so many seconds or until it is removed.
    async fn put(&self, key: &str, value: Value, keep_seconds: Option<u64>) -> Answer<()>;
    /// Removes a value. A missing one is no error.
    async fn remove(&self, key: &str) -> Answer<()>;
}

/// Publishes the events the manifest declares.
#[async_trait]
pub trait Publisher: Send + Sync {
    /// Publishes one event and gives back its id.
    async fn publish(&self, event: EventType, data: Value) -> Answer<EventId>;
}

/// What happens when the file is there already.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum WriteMode {
    /// It is left alone and the call fails.
    CreateNew,
    /// It is replaced as a whole, never half.
    Replace,
    /// The bytes are added at its end.
    Append,
}

/// The code of [`Folder::keep`] when the file is there with other bytes.
pub const OTHER_BYTES: &str = "other_bytes";

/// The one folder an operator named for this plugin.
#[async_trait]
pub trait Folder: Send + Sync {
    /// Writes a file. The name is a plain file name, never a path.
    async fn write(&self, file_name: &str, bytes: &[u8], mode: WriteMode) -> Answer<()>;

    /// Reads a file. None: there is no such file.
    async fn read(&self, file_name: &str) -> Answer<Option<Vec<u8>>> {
        Err(not_offered("read", file_name))
    }

    /// Removes a file, and says whether there was one.
    async fn remove(&self, file_name: &str) -> Answer<bool> {
        Err(not_offered("remove", file_name))
    }

    /// Keeps a file for good, in the folder `below` this one, which is made when it is not there. The file is whole and on
    /// the disk before it has its name, only the account of the server may read it, and one that is there already is left
    /// alone: the same bytes again are fine, other bytes are the permanent error [`OTHER_BYTES`]. Both names are plain
    /// ones, never a path.
    async fn keep(&self, _below: &str, file_name: &str, _bytes: &[u8]) -> Answer<()> {
        Err(not_offered("keep", file_name))
    }

    /// The names of its files, in no order. A name ending with `.part` is left out: [`WriteMode::Replace`] writes the
    /// bytes there first.
    async fn names(&self) -> Answer<Vec<String>> {
        Err(not_offered("list", "its files"))
    }
}

fn not_offered(what: &str, file_name: &str) -> CallError {
    let log = format!("this folder cannot {what} {file_name}");
    CallError::permanent("not_offered", log)
}

/// Hands out the contracts a plugin uses: a model, mail, or any other the manifest names.
pub trait Contracts: Send + Sync {
    /// The implementation this plugin may use.
    fn find(&self, contract: &ContractRef) -> Answer<AnyContract>;

    /// Every implementation this plugin may use, of a contract that many fill side by side, with the plugin it is of. One
    /// that could not be built stands in the list as its error.
    fn every(&self, contract: &ContractRef) -> Answer<Vec<(PartId, Answer<AnyContract>)>>;
}

/// The credentials of one account, opened for one use.
#[derive(Debug, Clone, Default)]
pub struct Credentials(BTreeMap<String, Secret>);

impl Credentials {
    /// Credentials by the names of their fields.
    #[must_use]
    pub const fn new(values: BTreeMap<String, Secret>) -> Self {
        Self(values)
    }

    /// The names that have a value.
    pub fn names(&self) -> impl Iterator<Item = &str> {
        self.0.keys().map(String::as_str)
    }
}

impl<const N: usize> From<[(&str, &str); N]> for Credentials {
    fn from(values: [(&str, &str); N]) -> Self {
        let values = values.map(|(name, value)| (name.to_owned(), Secret::new(value)));
        Self(BTreeMap::from(values))
    }
}

struct Parts {
    part: PartId,
    clock: Arc<dyn Clock>,
    workspace: Option<CallWorkspace>,
    certificates: Arc<[Vec<u8>]>,
    env: DeclaredEnv,
    settings: Map<String, Value>,
    credentials: Option<Credentials>,
    outbound: Option<Arc<dyn Outbound>>,
    wires: Option<Arc<dyn Wires>>,
    store: Option<Arc<dyn KeyValue>>,
    publisher: Option<Arc<dyn Publisher>>,
    folder: Option<Arc<dyn Folder>>,
    contracts: Option<Arc<dyn Contracts>>,
}

/// Everything a plugin has. A copy is cheap and shares the same parts.
#[derive(Clone)]
pub struct HostHandle(Arc<Parts>);

impl HostHandle {
    /// Puts a handle together. The host does this, and the test of a plugin.
    #[must_use]
    pub fn builder(part: impl Into<PartId>, clock: Arc<dyn Clock>) -> HostHandleBuilder {
        HostHandleBuilder(Parts {
            part: part.into(),
            clock,
            workspace: None,
            certificates: Arc::default(),
            env: DeclaredEnv::default(),
            settings: Map::new(),
            credentials: None,
            outbound: None,
            wires: None,
            store: None,
            publisher: None,
            folder: None,
            contracts: None,
        })
    }

    /// The plugin this handle was made for.
    #[must_use]
    pub fn part(&self) -> &PartId {
        &self.0.part
    }

    /// The current time.
    #[must_use]
    pub fn now(&self) -> OffsetDateTime {
        self.0.clock.now()
    }

    /// The workspace it was made for. None for the whole installation.
    #[must_use]
    pub fn workspace(&self) -> Option<CallWorkspace> {
        self.0.workspace
    }

    /// The certificates the operator trusts beside the public ones, each as DER, for a plugin that opens an encrypted
    /// connection of its own. Calls over [`HostHandle::http`] trust them already. They hold nothing secret.
    #[must_use]
    pub fn certificates(&self) -> &[Vec<u8>] {
        &self.0.certificates
    }

    /// The values of the variables the manifest declares.
    #[must_use]
    pub fn env(&self) -> &DeclaredEnv {
        &self.0.env
    }

    /// The settings of the workspace, checked against the manifest and with every default filled in.
    pub fn settings<T: DeserializeOwned>(&self) -> Answer<T> {
        serde_json::from_value(Value::Object(self.0.settings.clone()))
            .map_err(|error| CallError::halt("bad_settings", error.to_string()))
    }

    /// The credentials of the account. None when neither a person nor the operator gave any, which is something else
    /// than an account whose fields are empty.
    #[must_use]
    pub fn credentials(&self) -> Option<&Credentials> {
        self.0.credentials.as_ref()
    }

    /// A credential of the account by the name of its field. Without an account, a declared secret variable by its own
    /// name. An account is never filled up from the variables, because they belong to somebody else.
    pub fn secret(&self, name: &str) -> Answer<&Secret> {
        let found = match &self.0.credentials {
            Some(account) => account.0.get(name),
            None => self.0.env.secret(name),
        };
        found.ok_or_else(|| CallError::halt("missing_secret", format!("{name} has no value")))
    }

    /// Calls over HTTP.
    pub fn http(&self) -> Answer<&Arc<dyn Outbound>> {
        self.granted(self.0.outbound.as_ref(), "net.http")
    }

    /// Encrypted connections for a language that is no HTTP.
    pub fn wires(&self) -> Answer<&Arc<dyn Wires>> {
        self.granted(self.0.wires.as_ref(), "net.tcp")
    }

    /// Small values of its own.
    pub fn store(&self) -> Answer<&Arc<dyn KeyValue>> {
        self.granted(self.0.store.as_ref(), "store")
    }

    /// Publishing events.
    pub fn events(&self) -> Answer<&Arc<dyn Publisher>> {
        self.granted(self.0.publisher.as_ref(), "events.publish")
    }

    /// Writing files.
    pub fn folder(&self) -> Answer<&Arc<dyn Folder>> {
        self.granted(self.0.folder.as_ref(), "files.write")
    }

    /// A contract the manifest says it uses: a model with `model.call`, mail with `mail.send`, or any other. Ask for it
    /// in a call, because another plugin may not be built yet when this one is.
    pub fn contract<C: Contract + ?Sized>(&self) -> Answer<Arc<C>> {
        let contracts = self.granted(self.0.contracts.as_ref(), "uses")?;
        typed(&contracts.find(&C::CONTRACT)?)
    }

    /// Every implementation of a contract the manifest says it uses, for one that many fill side by side, such as page
    /// rules, with the id of its plugin. One that could not be built is an error in the list: go on with the others, and
    /// say in the result which plugin is missing and the code of its error. The id is for that and for nothing else.
    pub fn contracts<C: Contract + ?Sized>(&self) -> Answer<Vec<(PartId, Answer<Arc<C>>)>> {
        let contracts = self.granted(self.0.contracts.as_ref(), "uses")?;
        let found = contracts.every(&C::CONTRACT)?.into_iter();
        Ok(found
            .map(|(plugin, built)| (plugin, built.and_then(|built| typed(&built))))
            .collect())
    }

    fn granted<'a, T>(&self, part: Option<&'a T>, capability: &str) -> Answer<&'a T> {
        part.ok_or_else(|| {
            let log = format!("{} was not granted {capability}", self.0.part);
            CallError::halt("not_granted", log)
        })
    }
}

fn typed<C: Contract + ?Sized>(found: &AnyContract) -> Answer<Arc<C>> {
    found.get::<C>().ok_or_else(|| {
        let log = format!("{} is served by something else", C::CONTRACT);
        CallError::halt("wrong_contract", log)
    })
}

impl std::fmt::Debug for HostHandle {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "HostHandle({})", self.0.part)
    }
}

/// Puts a [`HostHandle`] together.
pub struct HostHandleBuilder(Parts);

impl HostHandleBuilder {
    /// For this workspace.
    #[must_use]
    pub const fn workspace(mut self, workspace: CallWorkspace) -> Self {
        self.0.workspace = Some(workspace);
        self
    }

    /// With the certificates the operator trusts beside the public ones, each as DER.
    #[must_use]
    pub fn certificates(mut self, certificates: impl Into<Arc<[Vec<u8>]>>) -> Self {
        self.0.certificates = certificates.into();
        self
    }

    /// With the values of its variables.
    #[must_use]
    pub fn env(mut self, env: DeclaredEnv) -> Self {
        self.0.env = env;
        self
    }

    /// With these settings.
    #[must_use]
    pub fn settings(mut self, settings: Map<String, Value>) -> Self {
        self.0.settings = settings;
        self
    }

    /// With the credentials of an account.
    #[must_use]
    pub fn credentials(mut self, credentials: impl Into<Credentials>) -> Self {
        self.0.credentials = Some(credentials.into());
        self
    }

    /// Granted calls over HTTP.
    #[must_use]
    pub fn outbound(mut self, outbound: Arc<dyn Outbound>) -> Self {
        self.0.outbound = Some(outbound);
        self
    }

    /// Granted encrypted connections.
    #[must_use]
    pub fn wires(mut self, wires: Arc<dyn Wires>) -> Self {
        self.0.wires = Some(wires);
        self
    }

    /// Granted values of its own.
    #[must_use]
    pub fn store(mut self, store: Arc<dyn KeyValue>) -> Self {
        self.0.store = Some(store);
        self
    }

    /// Granted publishing.
    #[must_use]
    pub fn publisher(mut self, publisher: Arc<dyn Publisher>) -> Self {
        self.0.publisher = Some(publisher);
        self
    }

    /// Granted a folder.
    #[must_use]
    pub fn folder(mut self, folder: Arc<dyn Folder>) -> Self {
        self.0.folder = Some(folder);
        self
    }

    /// Granted other contracts.
    #[must_use]
    pub fn contracts(mut self, contracts: Arc<dyn Contracts>) -> Self {
        self.0.contracts = Some(contracts);
        self
    }

    /// The handle.
    #[must_use]
    pub fn build(self) -> HostHandle {
        HostHandle(Arc::new(self.0))
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use ever_pinler_core::clock::FixedClock;
    use ever_pinler_core::contract::Failure;
    use ever_pinler_core::env::{Env, EnvVar};
    use ever_pinler_core::name::PluginId;

    use super::*;

    fn builder() -> HostHandleBuilder {
        let clock = Arc::new(FixedClock::at(OffsetDateTime::UNIX_EPOCH));
        HostHandle::builder(PluginId::from_static("example.echo"), clock)
    }

    #[test]
    fn what_was_not_granted_is_an_error_that_stops_the_plugin() {
        let handle = builder().build();
        let refused = handle.http().map(|_| ()).expect_err("not granted");
        assert_eq!(refused.kind, Failure::Halt);
        assert_eq!(refused.code, "not_granted");
        assert!(refused.log.contains("example.echo"), "{}", refused.log);
        let refused = handle.wires().map(|_| ()).expect_err("not granted");
        assert!(refused.log.contains("net.tcp"), "{}", refused.log);
        assert!(handle.store().is_err());
        assert!(handle.events().is_err());
        assert!(handle.folder().is_err());
    }

    #[test]
    fn an_account_is_never_filled_up_from_the_variables() {
        let values = [("PINLER_EXAMPLE_PASSWORD", "operators-password")];
        let values = values.map(|(name, value)| (name.to_owned(), value.to_owned()));
        let password = EnvVar::optional("PINLER_EXAMPLE_PASSWORD", "The password.").secret();
        let env = Env::from_source(HashMap::from(values)).declared(&[password]);
        let env = env.expect("a declared variable");
        let without = builder().env(env.clone()).build();
        let found = without.secret("PINLER_EXAMPLE_PASSWORD").expect("a value");
        assert_eq!(found.reveal(), "operators-password");

        let connected = builder().env(env).credentials([("login", "ana")]).build();
        assert_eq!(connected.secret("login").expect("a value").reveal(), "ana");
        let missing = connected.secret("PINLER_EXAMPLE_PASSWORD");
        assert_eq!(missing.expect_err("no value").code, "missing_secret");
    }

    #[test]
    fn no_account_and_an_empty_account_are_different() {
        assert!(builder().build().credentials().is_none());
        let empty = builder().credentials([]).build();
        assert_eq!(empty.credentials().expect("an account").names().count(), 0);
        let filled = builder().credentials([("apiKey", "made-up")]).build();
        assert_eq!(filled.secret("apiKey").expect("a key").reveal(), "made-up");
        assert_eq!(
            filled.secret("other").expect_err("none").code,
            "missing_secret"
        );
    }
}
