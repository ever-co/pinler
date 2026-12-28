// SPDX-License-Identifier: Apache-2.0
//! Contracts: how modules and plugins call each other without knowing each other.
//!
//! A contract is a trait whose every input and output is plain data with a schema. The [`contract!`](crate::contract!)
//! macro writes the trait from a short declaration, together with its JSON form, so the same contract can be served by
//! a crate in this program, by another process, or by a service of an operator, and the caller cannot tell.
//!
//! ```
//! use ever_pinler_core::contract;
//! use schemars::JsonSchema;
//! use serde::{Deserialize, Serialize};
//!
//! /// A text to count.
//! #[derive(Serialize, Deserialize, JsonSchema)]
//! pub struct Text { pub text: String }
//! /// Its length.
//! #[derive(Serialize, Deserialize, JsonSchema)]
//! pub struct Length { pub words: usize }
//!
//! contract! {
//!     /// Counts words.
//!     pub trait WordCount = "example.word-count" @ 1, Contribution {
//!         /// Counts the words of one text.
//!         fn count(Text) -> Length as "count", resend Safe;
//!     }
//! }
//! ```

use std::any::Any;
use std::borrow::Cow;
use std::sync::Arc;

use async_trait::async_trait;
use schemars::{JsonSchema, Schema};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use time::OffsetDateTime;

use crate::id::{CallId, WorkspaceId};
use crate::name::{ContractName, NameError, OperationName};
use crate::principal::WorkspaceKind;
use crate::scope::TenantScope;
use crate::transaction::Transaction;

/// A contract with its major version, written `research.provider@1`. Within a major a contract only grows.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct ContractRef {
    /// Its name.
    pub name: ContractName,
    /// Its major version.
    pub major: u16,
}

impl ContractRef {
    /// A contract named in code. Used in a constant, a wrong name does not compile.
    #[must_use]
    pub const fn from_static(name: &'static str, major: u16) -> Self {
        Self {
            name: ContractName::from_static(name),
            major,
        }
    }

    /// The variable an operator chooses the provider of this contract with: `PINLER_<SEAM>_PROVIDER`.
    #[must_use]
    pub fn provider_variable(&self) -> String {
        let seam = self.name.as_str().replace(['.', '-'], "_");
        format!("PINLER_{}_PROVIDER", seam.to_ascii_uppercase())
    }
}

impl std::fmt::Display for ContractRef {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "{}@{}", self.name, self.major)
    }
}

impl std::fmt::Debug for ContractRef {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "ContractRef({self})")
    }
}

impl std::str::FromStr for ContractRef {
    type Err = NameError;

    fn from_str(text: &str) -> Result<Self, Self::Err> {
        let refused = || NameError {
            kind: "contract",
            rule: "a name, `@` and a major version from 1 on",
            value: text.to_owned(),
        };
        let (name, major) = text.split_once('@').ok_or_else(refused)?;
        let major = major.parse().map_err(|_| refused())?;
        if major == 0 {
            return Err(refused());
        }
        Ok(Self {
            name: ContractName::parse(name)?,
            major,
        })
    }
}

impl TryFrom<String> for ContractRef {
    type Error = NameError;

    fn try_from(text: String) -> Result<Self, Self::Error> {
        text.parse()
    }
}

impl From<ContractRef> for String {
    fn from(contract: ContractRef) -> Self {
        contract.to_string()
    }
}

impl JsonSchema for ContractRef {
    fn schema_name() -> Cow<'static, str> {
        "ContractRef".into()
    }

    fn json_schema(_: &mut schemars::SchemaGenerator) -> Schema {
        schemars::json_schema!({
            "type": "string",
            "pattern": "^[a-z][a-z0-9]*([.-][a-z0-9]+)*@[1-9][0-9]*$",
        })
    }
}

/// How many implementations of a contract work side by side, and who chooses among them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum SeamKind {
    /// One per installation, chosen by the operator with `PINLER_<SEAM>_PROVIDER`.
    Provider,
    /// Many side by side, each on when it is in the build and switched on.
    Contribution,
    /// Many per workspace, each with the account and the sealed credentials the workspace connected.
    Connection,
    /// Offered by one module to the others.
    Service,
}

/// Whether the same call may be sent a second time when its answer was lost.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Resend {
    /// A repeat does no harm.
    Safe,
    /// A repeat could cost money or do the thing twice. Once it may have arrived it is never sent again.
    Never,
}

impl Resend {
    /// What the caller learns. A lost answer is worth another try only where a repeat is safe; elsewhere nobody knows
    /// whether the thing was done, and the caller has to be told. [`contract!`](crate::contract!) puts this between
    /// every implementation and its callers, so neither side has to think of it.
    pub fn settle<T>(self, answer: Answer<T>) -> Answer<T> {
        match (self, answer) {
            (Self::Never, Err(error)) if error.code == CallError::ANSWER_LOST => Err(CallError {
                person: error.person,
                ..CallError::outcome_unknown(error.log)
            }),
            (_, answer) => answer,
        }
    }
}

/// What a contract says about one of its operations.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct OperationSpec {
    /// The name in the JSON form.
    pub name: OperationName,
    /// Whether a repeat is safe.
    pub resend: Resend,
    /// Whether it answers in pieces before its final answer.
    pub pieces: bool,
    /// Whether it works in the transaction of its caller. Such an operation has no JSON form.
    pub in_transaction: bool,
    /// The schema of its input.
    pub input: Schema,
    /// The schema of its answer.
    pub output: Schema,
    /// The schema of one piece, for an operation that answers in pieces.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub piece: Option<Schema>,
}

/// The workspace a call is made for, as much as the other side may know.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CallWorkspace {
    /// Its id.
    pub id: WorkspaceId,
    /// What kind it is.
    pub kind: WorkspaceKind,
}

/// What travels with every call beside its input. A member it does not know is refused, so a credential can never ride
/// along: credentials reach a plugin through its host handle, or beside the envelope in a transport of its own.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Call {
    /// The id of this call. A repeat carries the same one.
    pub id: CallId,
    /// The workspace. Absent when the contract keeps it from its plugins, or when the call is for the installation.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub workspace: Option<CallWorkspace>,
    /// The connected account the call uses, when there is one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub connection: Option<String>,
    /// When the caller stops waiting.
    #[serde(with = "time::serde::rfc3339")]
    #[schemars(with = "String", extend("format" = "date-time"))]
    pub deadline: OffsetDateTime,
}

impl Call {
    /// A call for the installation itself.
    #[must_use]
    pub const fn new(id: CallId, deadline: OffsetDateTime) -> Self {
        Self {
            id,
            workspace: None,
            connection: None,
            deadline,
        }
    }

    /// The same call for a workspace.
    #[must_use]
    pub const fn in_workspace(mut self, id: WorkspaceId, kind: WorkspaceKind) -> Self {
        self.workspace = Some(CallWorkspace { id, kind });
        self
    }

    /// Whose data a service works on. A call without a workspace is refused.
    pub fn scope(&self) -> Answer<TenantScope> {
        let workspace = self.workspace.ok_or_else(|| {
            CallError::permanent(
                "no_workspace",
                "this operation needs a call for a workspace",
            )
        })?;
        Ok(TenantScope::for_workspace(workspace.id))
    }

    /// The same call with a connected account.
    #[must_use]
    pub fn with_connection(mut self, connection: impl Into<String>) -> Self {
        self.connection = Some(connection.into());
        self
    }
}

/// A call in its JSON form. A member it does not know, such as credentials, is refused.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Envelope {
    /// The contract and its major version.
    pub contract: ContractRef,
    /// The operation.
    pub operation: OperationName,
    /// Who calls, for whom and until when.
    pub call: Call,
    /// The input of the operation.
    pub input: Value,
}

/// What the caller does after a failure.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Failure {
    /// Try again later. Never for an operation marked [`Resend::Never`].
    Retry,
    /// This call will never work.
    Permanent,
    /// Nothing with this account or this plugin will work until a person changes something.
    Halt,
}

/// Why a call failed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, thiserror::Error)]
#[error("{code}: {log}")]
pub struct CallError {
    /// What the caller does now.
    pub kind: Failure,
    /// A stable word for programs.
    pub code: Cow<'static, str>,
    /// What happened, for the log. Never a secret, never shown to a person.
    pub log: String,
    /// The sentence a person may read, when the contract allows one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub person: Option<String>,
    /// How many seconds to wait before the next try, when the other side said so.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wait_seconds: Option<u64>,
}

impl CallError {
    fn new(kind: Failure, code: &'static str, log: impl Into<String>) -> Self {
        Self {
            kind,
            code: Cow::Borrowed(code),
            log: log.into(),
            person: None,
            wait_seconds: None,
        }
    }

    /// Worth another try later.
    #[must_use]
    pub fn retry(code: &'static str, log: impl Into<String>) -> Self {
        Self::new(Failure::Retry, code, log)
    }

    /// Not worth another try.
    #[must_use]
    pub fn permanent(code: &'static str, log: impl Into<String>) -> Self {
        Self::new(Failure::Permanent, code, log)
    }

    /// Stop using this account or plugin until a person has looked.
    #[must_use]
    pub fn halt(code: &'static str, log: impl Into<String>) -> Self {
        Self::new(Failure::Halt, code, log)
    }

    /// The code of a call that went out and got no answer.
    pub const ANSWER_LOST: &str = "answer_lost";

    /// The call may have arrived and no answer came back. Worth another try where a repeat is safe, see
    /// [`Resend::settle`].
    #[must_use]
    pub fn answer_lost(log: impl Into<String>) -> Self {
        Self::retry(Self::ANSWER_LOST, log)
    }

    /// The call went out and its answer was lost, so nobody knows whether it was done. It is not sent again.
    #[must_use]
    pub fn outcome_unknown(log: impl Into<String>) -> Self {
        Self::permanent("outcome_unknown", log)
    }

    /// Adds the sentence a person may read.
    #[must_use]
    pub fn person(mut self, sentence: impl Into<String>) -> Self {
        self.person = Some(sentence.into());
        self
    }

    /// Adds how long to wait.
    #[must_use]
    pub const fn wait(mut self, seconds: u64) -> Self {
        self.wait_seconds = Some(seconds);
        self
    }
}

/// What every operation of every contract returns.
pub type Answer<T> = Result<T, CallError>;

/// Takes the pieces of an answer that comes in pieces.
#[async_trait]
pub trait PieceSink: Send {
    /// Takes the next piece. An error means the caller is gone and the operation may stop.
    async fn piece(&mut self, piece: Value) -> Answer<()>;
}

/// A sink for operations that answer at once.
#[derive(Debug, Clone, Copy, Default)]
pub struct NoPieces;

#[async_trait]
impl PieceSink for NoPieces {
    async fn piece(&mut self, _: Value) -> Answer<()> {
        Ok(())
    }
}

/// Takes the typed pieces of an operation that answers in pieces, for example the text of a model as it is written. The
/// final answer comes after the last piece and holds everything again, so a caller that keeps no piece loses nothing.
#[async_trait]
pub trait Pieces<T: Send + 'static>: Send {
    /// Takes the next piece. An error means the caller is gone and the operation may stop.
    async fn piece(&mut self, piece: T) -> Answer<()>;
}

/// Keeps every piece, in order.
#[async_trait]
impl<T: Send + 'static> Pieces<T> for Vec<T> {
    async fn piece(&mut self, piece: T) -> Answer<()> {
        self.push(piece);
        Ok(())
    }
}

/// Passes a sink on. [`contract!`](crate::contract!) calls it so that the type of the pieces is named once.
#[doc(hidden)]
pub fn pass<T: Send + 'static>(pieces: &mut dyn Pieces<T>) -> &mut dyn Pieces<T> {
    pieces
}

/// Writes typed pieces into the JSON form.
#[doc(hidden)]
pub struct JsonPieces<'a>(pub &'a mut dyn PieceSink);

#[async_trait]
impl<T: Serialize + Send + 'static> Pieces<T> for JsonPieces<'_> {
    async fn piece(&mut self, piece: T) -> Answer<()> {
        let piece = write_json(&piece)?;
        self.0.piece(piece).await
    }
}

/// Reads pieces of the JSON form into typed ones.
#[doc(hidden)]
pub struct TypedPieces<'a, T: Send + 'static>(pub &'a mut dyn Pieces<T>);

#[async_trait]
impl<T: DeserializeOwned + Send + 'static> PieceSink for TypedPieces<'_, T> {
    async fn piece(&mut self, piece: Value) -> Answer<()> {
        let piece = read_answer(piece)?;
        self.0.piece(piece).await
    }
}

/// The sink a call in the JSON form hands to the other side.
#[doc(hidden)]
#[macro_export]
macro_rules! __contract_sink {
    () => {
        &mut $crate::contract::NoPieces
    };
    ($pieces:ident, $piece:ty) => {
        &mut $crate::contract::TypedPieces::<$piece>($pieces)
    };
}

/// The typed sink an implementation gets from a call in the JSON form.
#[doc(hidden)]
#[macro_export]
macro_rules! __contract_typed_sink {
    ($pieces:ident, $piece:ty) => {
        $crate::contract::pass::<$piece>(&mut $crate::contract::JsonPieces(&mut *$pieces))
    };
}

/// The JSON form of a contract: one function for all operations. An adapter for another process, another server or a
/// sandbox is an endpoint.
#[async_trait]
pub trait Endpoint: Send + Sync {
    /// Runs one call. Pieces, if the operation has any, go into the sink before the final answer.
    async fn call(&self, envelope: Envelope, pieces: &mut dyn PieceSink) -> Answer<Value>;
}

/// A contract as the host sees it. [`contract!`](crate::contract!) implements it for `dyn YourTrait`.
pub trait Contract: Send + Sync + 'static {
    /// Its name and major version.
    const CONTRACT: ContractRef;
    /// How many implementations work side by side.
    const SEAM: SeamKind;

    /// Its operations with their schemas.
    fn operations() -> Vec<OperationSpec>;

    /// The JSON form of an implementation.
    fn endpoint(implementation: Arc<Self>) -> Arc<dyn Endpoint>;

    /// An implementation that forwards every call to a JSON form.
    fn remote(endpoint: Arc<dyn Endpoint>) -> Arc<Self>;

    /// The same implementation with [`Resend::settle`] after every operation. [`AnyContract`] holds no other, so
    /// nobody calls one without it.
    fn settled(implementation: Arc<Self>) -> Arc<Self>;
}

/// An implementation of some contract, so a registry can hold all of them in one list.
#[derive(Clone)]
pub struct AnyContract {
    contract: ContractRef,
    implementation: Arc<dyn Any + Send + Sync>,
}

impl AnyContract {
    /// Takes an implementation in.
    #[must_use]
    pub fn new<C: Contract + ?Sized>(implementation: Arc<C>) -> Self {
        Self {
            contract: C::CONTRACT,
            implementation: Arc::new(C::settled(implementation)),
        }
    }

    /// Which contract it implements.
    #[must_use]
    pub const fn contract(&self) -> &ContractRef {
        &self.contract
    }

    /// The implementation, when it is one of `C`.
    #[must_use]
    pub fn get<C: Contract + ?Sized>(&self) -> Option<Arc<C>> {
        self.implementation.downcast_ref::<Arc<C>>().cloned()
    }
}

impl std::fmt::Debug for AnyContract {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "AnyContract({})", self.contract)
    }
}

/// The input of an operation that needs none.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
pub struct Nothing {}

/// Reads the input of a call in its JSON form.
pub fn read_input<T: DeserializeOwned>(input: Value) -> Answer<T> {
    serde_json::from_value(input)
        .map_err(|error| CallError::permanent("bad_input", error.to_string()))
}

/// Reads the answer of a call in its JSON form.
pub fn read_answer<T: DeserializeOwned>(answer: Value) -> Answer<T> {
    serde_json::from_value(answer)
        .map_err(|error| CallError::permanent("bad_answer", error.to_string()))
}

/// Writes an input or an answer in its JSON form.
pub fn write_json<T: Serialize>(value: &T) -> Answer<Value> {
    serde_json::to_value(value)
        .map_err(|error| CallError::permanent("not_serialisable", error.to_string()))
}

/// The answer to a call that came in its JSON form and needs a transaction of this program.
#[doc(hidden)]
pub fn no_transaction<'a>(contract: &ContractRef, operation: &str) -> Answer<&'a dyn Transaction> {
    Err(needs_transaction(contract, operation))
}

/// Keeps a transaction from a service outside this program.
#[doc(hidden)]
pub fn keep_transaction(
    contract: &ContractRef,
    operation: &str,
    _: &dyn Transaction,
) -> Answer<()> {
    Err(needs_transaction(contract, operation))
}

fn needs_transaction(contract: &ContractRef, operation: &str) -> CallError {
    let log = format!(
        "{operation} of {contract} works in a transaction, which does not leave this program"
    );
    CallError::permanent("needs_transaction", log)
}

/// Writes a contract: the trait, its operations with their schemas, and both directions of its JSON form.
///
/// The word after the version is a [`SeamKind`](crate::contract::SeamKind). Each operation names its input, its
/// answer, its name in the JSON form and a [`Resend`](crate::contract::Resend) mark. See the
/// [module](crate::contract) for an example.
///
/// An operation of a service can work in the [`Transaction`](crate::transaction::Transaction) of its caller. It says so
/// before its input, and works inside this program only:
///
/// ```
/// use ever_pinler_core::contract;
/// use ever_pinler_core::contract::Nothing;
///
/// contract! {
///     /// Hands out places.
///     pub trait Places = "example.places" @ 1, Service {
///         /// Takes a place, which is given back when the transaction is undone.
///         fn take(in transaction, Nothing) -> Nothing as "take", resend Never;
///     }
/// }
/// ```
///
/// A plugin never gets a transaction, so this does not compile:
///
/// ```compile_fail
/// use ever_pinler_core::contract;
/// use ever_pinler_core::contract::Nothing;
///
/// contract! {
///     /// Hands out places.
///     pub trait Places = "example.places" @ 1, Contribution {
///         /// Takes a place.
///         fn take(in transaction, Nothing) -> Nothing as "take", resend Never;
///     }
/// }
/// ```
///
/// An operation that answers in pieces names their type last. Its implementation gets a [`Pieces`] sink, and its final
/// answer still holds everything:
///
/// ```
/// use ever_pinler_core::contract;
/// use ever_pinler_core::contract::Nothing;
///
/// contract! {
///     /// Tells a story.
///     pub trait Teller = "example.teller" @ 1, Contribution {
///         /// The story, a sentence at a time, then the whole story.
///         fn tell(Nothing) -> String as "tell", resend Never, pieces String;
///     }
/// }
/// ```
///
/// Everything crosses the JSON form as owned data, so a type that borrows does not compile:
///
/// ```compile_fail
/// use ever_pinler_core::contract;
/// use schemars::JsonSchema;
/// use serde::{Deserialize, Serialize};
///
/// /// A text that lives somewhere else.
/// #[derive(Serialize, Deserialize, JsonSchema)]
/// pub struct Text<'a> { pub text: &'a str }
///
/// contract! {
///     /// Counts words.
///     pub trait WordCount = "example.word-count" @ 1, Contribution {
///         /// Counts the words of one text.
///         fn count(Text<'static>) -> u64 as "count", resend Safe;
///     }
/// }
/// ```
#[macro_export]
macro_rules! contract {
    (
        $(#[$meta:meta])*
        $vis:vis trait $name:ident = $contract:literal @ $major:literal, $seam:ident {
            $(
                $(#[$operation_meta:meta])*
                fn $operation:ident($(in $transaction:ident,)? $input:ty) -> $output:ty
                    as $wire:literal, resend $resend:ident $(, pieces $piece:ty)?;
            )+
        }
    ) => {
        $(#[$meta])*
        #[$crate::async_trait]
        $vis trait $name: Send + Sync {
            $(
                $(#[$operation_meta])*
                async fn $operation(
                    &self,
                    call: &$crate::contract::Call,
                    $($transaction: &dyn $crate::transaction::Transaction,)?
                    input: $input,
                    $(pieces: &mut dyn $crate::contract::Pieces<$piece>,)?
                ) -> $crate::contract::Answer<$output>;
            )+
        }

        const _: () = {
            struct Served(::std::sync::Arc<dyn $name>);

            #[$crate::async_trait]
            impl $crate::contract::Endpoint for Served {
                #[allow(unused_variables, reason = "only an operation that answers in pieces uses the sink")]
                async fn call(
                    &self,
                    envelope: $crate::contract::Envelope,
                    pieces: &mut dyn $crate::contract::PieceSink,
                ) -> $crate::contract::Answer<$crate::support::serde_json::Value> {
                    let expected = <dyn $name as $crate::contract::Contract>::CONTRACT;
                    if envelope.contract != expected {
                        return Err($crate::contract::CallError::halt(
                            "unknown_contract",
                            format!("{} was asked for, this is {}", envelope.contract, expected),
                        ));
                    }
                    match envelope.operation.as_str() {
                        $(
                            $wire => {
                                $(
                                    let $transaction =
                                        $crate::contract::no_transaction(&expected, $wire)?;
                                )?
                                let input: $input = $crate::contract::read_input(envelope.input)?;
                                let answer = self
                                    .0
                                    .$operation(
                                        &envelope.call,
                                        $($transaction,)?
                                        input,
                                        $($crate::__contract_typed_sink!(pieces, $piece),)?
                                    )
                                    .await?;
                                $crate::contract::write_json(&answer)
                            }
                        )+
                        unknown => Err($crate::contract::CallError::permanent(
                            "unknown_operation",
                            format!("{expected} has no operation {unknown}"),
                        )),
                    }
                }
            }

            struct Remote(::std::sync::Arc<dyn $crate::contract::Endpoint>);

            #[$crate::async_trait]
            impl $name for Remote {
                $(
                    async fn $operation(
                        &self,
                        call: &$crate::contract::Call,
                        $($transaction: &dyn $crate::transaction::Transaction,)?
                        input: $input,
                        $(pieces: &mut dyn $crate::contract::Pieces<$piece>,)?
                    ) -> $crate::contract::Answer<$output> {
                        $(
                            let contract = <dyn $name as $crate::contract::Contract>::CONTRACT;
                            $crate::contract::keep_transaction(&contract, $wire, $transaction)?;
                        )?
                        let envelope = $crate::contract::Envelope {
                            contract: <dyn $name as $crate::contract::Contract>::CONTRACT,
                            operation: const { $crate::name::OperationName::from_static($wire) },
                            call: call.clone(),
                            input: $crate::contract::write_json(&input)?,
                        };
                        let answer = self
                            .0
                            .call(envelope, $crate::__contract_sink!($(pieces, $piece)?))
                            .await;
                        let answer = $crate::contract::Resend::$resend.settle(answer)?;
                        $crate::contract::read_answer(answer)
                    }
                )+
            }

            struct Settled(::std::sync::Arc<dyn $name>);

            #[$crate::async_trait]
            impl $name for Settled {
                $(
                    async fn $operation(
                        &self,
                        call: &$crate::contract::Call,
                        $($transaction: &dyn $crate::transaction::Transaction,)?
                        input: $input,
                        $(pieces: &mut dyn $crate::contract::Pieces<$piece>,)?
                    ) -> $crate::contract::Answer<$output> {
                        let answer = self
                            .0
                            .$operation(
                                call,
                                $($transaction,)?
                                input,
                                $($crate::contract::pass::<$piece>(pieces),)?
                            )
                            .await;
                        $crate::contract::Resend::$resend.settle(answer)
                    }
                )+
            }

            impl $crate::contract::Contract for dyn $name {
                const CONTRACT: $crate::contract::ContractRef =
                    $crate::contract::ContractRef::from_static($contract, $major);
                const SEAM: $crate::contract::SeamKind = $crate::contract::SeamKind::$seam;

                fn operations() -> Vec<$crate::contract::OperationSpec> {
                    vec![
                        $(
                            $crate::contract::OperationSpec {
                                name: const { $crate::name::OperationName::from_static($wire) },
                                resend: $crate::contract::Resend::$resend,
                                pieces: {
                                    let named: &[&str] = &[$(stringify!($piece))?];
                                    !named.is_empty()
                                },
                                piece: [$($crate::support::schemars::schema_for!($piece))?]
                                    .into_iter()
                                    .next(),
                                in_transaction: {
                                    let named: &[&str] = &[$(stringify!($transaction))?];
                                    !named.is_empty()
                                },
                                input: $crate::support::schemars::schema_for!($input),
                                output: $crate::support::schemars::schema_for!($output),
                            },
                        )+
                    ]
                }

                fn endpoint(
                    implementation: ::std::sync::Arc<Self>,
                ) -> ::std::sync::Arc<dyn $crate::contract::Endpoint> {
                    ::std::sync::Arc::new(Served(implementation))
                }

                fn remote(
                    endpoint: ::std::sync::Arc<dyn $crate::contract::Endpoint>,
                ) -> ::std::sync::Arc<Self> {
                    ::std::sync::Arc::new(Remote(endpoint))
                }

                fn settled(implementation: ::std::sync::Arc<Self>) -> ::std::sync::Arc<Self> {
                    ::std::sync::Arc::new(Settled(implementation))
                }
            }

            $($(
                assert!(
                    matches!(
                        $crate::contract::SeamKind::$seam,
                        $crate::contract::SeamKind::Service
                    ),
                    concat!(stringify!($transaction), ": only a service gets one"),
                );
            )?)+
        };
    };
}

#[cfg(test)]
mod tests {
    use std::pin::pin;
    use std::task::{Context, Poll, Waker};

    use uuid::Uuid;

    use super::*;

    /// A name to greet.
    #[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
    struct Greet {
        /// The name.
        name: String,
    }

    /// The greeting.
    #[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
    struct Greeting {
        /// The text.
        text: String,
    }

    contract! {
        /// Greets people.
        trait Greeter = "example.greeter" @ 1, Contribution {
            /// Greets one person.
            fn greet(Greet) -> Greeting as "greet", resend Safe;
            /// Greets one person by post, which costs a stamp.
            fn greet_by_post(Greet) -> Nothing as "greet-by-post", resend Never;
        }
    }

    struct Polite;

    #[async_trait]
    impl Greeter for Polite {
        async fn greet(&self, _: &Call, input: Greet) -> Answer<Greeting> {
            Ok(Greeting {
                text: format!("Good morning, {}", input.name),
            })
        }

        async fn greet_by_post(&self, _: &Call, _: Greet) -> Answer<Nothing> {
            Err(CallError::halt("no_stamps", "the drawer is empty").person("Buy stamps first."))
        }
    }

    /// Runs a future that never waits.
    fn now<T>(future: impl Future<Output = T>) -> T {
        let mut future = pin!(future);
        match future
            .as_mut()
            .poll(&mut Context::from_waker(Waker::noop()))
        {
            Poll::Ready(value) => value,
            Poll::Pending => panic!("the future waits"),
        }
    }

    fn call() -> Call {
        Call::new(CallId(Uuid::nil()), OffsetDateTime::UNIX_EPOCH)
    }

    fn ana() -> Greet {
        Greet {
            name: "Ana".to_owned(),
        }
    }

    #[test]
    fn a_call_through_json_gives_the_same_answer_and_the_same_error() {
        let direct: Arc<dyn Greeter> = Arc::new(Polite);
        let endpoint = <dyn Greeter as Contract>::endpoint(Arc::clone(&direct));
        let remote = <dyn Greeter as Contract>::remote(endpoint);
        assert_eq!(
            now(direct.greet(&call(), ana())),
            now(remote.greet(&call(), ana()))
        );
        let refused = now(remote.greet_by_post(&call(), ana())).expect_err("no stamps");
        assert_eq!(refused.kind, Failure::Halt);
        assert_eq!(refused.person.as_deref(), Some("Buy stamps first."));
    }

    /// Every answer is lost on its way back.
    struct Lossy;

    #[async_trait]
    impl Greeter for Lossy {
        async fn greet(&self, _: &Call, _: Greet) -> Answer<Greeting> {
            Err(CallError::answer_lost("no answer in time"))
        }

        async fn greet_by_post(&self, _: &Call, _: Greet) -> Answer<Nothing> {
            Err(CallError::answer_lost("no answer in time").person("Ask at the post office."))
        }
    }

    #[test]
    fn a_lost_answer_is_worth_another_try_only_where_a_repeat_is_safe() {
        let held = AnyContract::new::<dyn Greeter>(Arc::new(Lossy));
        let held = held.get::<dyn Greeter>().expect("the same contract");
        let endpoint = <dyn Greeter as Contract>::endpoint(Arc::new(Lossy));
        let remote = <dyn Greeter as Contract>::remote(endpoint);
        for greeter in [held, remote] {
            let safe = now(greeter.greet(&call(), ana())).expect_err("no answer");
            assert_eq!((safe.kind, &*safe.code), (Failure::Retry, "answer_lost"));
            let paid = now(greeter.greet_by_post(&call(), ana())).expect_err("no answer");
            let expected = (Failure::Permanent, "outcome_unknown");
            assert_eq!((paid.kind, &*paid.code), expected);
            assert_eq!(paid.log, "no answer in time");
            assert_eq!(paid.person.as_deref(), Some("Ask at the post office."));
        }
    }

    #[test]
    fn a_call_that_never_left_may_be_sent_again() {
        let refused: Answer<Nothing> = Err(CallError::retry("not_reached", "nobody listens"));
        let settled = Resend::Never.settle(refused.clone());
        assert_eq!(settled, refused);
    }

    contract! {
        /// Hands out places.
        trait Places = "example.places" @ 1, Service {
            /// Takes a place together with what the caller does.
            fn take(in transaction, Nothing) -> Nothing as "take", resend Never;
            /// Counts the places that are left.
            fn left(Nothing) -> u64 as "left", resend Safe;
        }
    }

    /// Hands a place to whoever holds a ticket.
    struct Ticket(bool);

    impl Transaction for Ticket {}

    struct Hall;

    #[async_trait]
    impl Places for Hall {
        async fn take(
            &self,
            _: &Call,
            transaction: &dyn Transaction,
            _: Nothing,
        ) -> Answer<Nothing> {
            let transaction: &dyn Any = transaction;
            match transaction.downcast_ref::<Ticket>() {
                Some(Ticket(true)) => Ok(Nothing {}),
                _ => Err(CallError::permanent("no_ticket", "another transaction")),
            }
        }

        async fn left(&self, _: &Call, _: Nothing) -> Answer<u64> {
            Ok(3)
        }
    }

    #[test]
    fn a_service_works_in_the_transaction_of_its_caller() {
        let held = AnyContract::new::<dyn Places>(Arc::new(Hall));
        let hall = held.get::<dyn Places>().expect("the same contract");
        assert_eq!(
            now(hall.take(&call(), &Ticket(true), Nothing {})),
            Ok(Nothing {})
        );
        let refused = now(hall.take(&call(), &Ticket(false), Nothing {}));
        assert_eq!(refused.expect_err("no ticket").code, "no_ticket");
        let operations = <dyn Places as Contract>::operations();
        let marks: Vec<bool> = operations.iter().map(|one| one.in_transaction).collect();
        assert_eq!(marks, [true, false]);
    }

    #[test]
    fn a_transaction_never_leaves_the_program() {
        let endpoint = <dyn Places as Contract>::endpoint(Arc::new(Hall));
        let sent = Envelope {
            contract: <dyn Places as Contract>::CONTRACT,
            operation: OperationName::from_static("take"),
            call: call(),
            input: serde_json::json!({}),
        };
        let refused = now(endpoint.call(sent, &mut NoPieces)).expect_err("no transaction");
        assert_eq!(refused.code, "needs_transaction");
        let remote = <dyn Places as Contract>::remote(endpoint);
        let refused = now(remote.take(&call(), &Ticket(true), Nothing {}));
        assert_eq!(
            refused.expect_err("it stays here").code,
            "needs_transaction"
        );
        assert_eq!(now(remote.left(&call(), Nothing {})), Ok(3));
    }

    #[test]
    fn an_envelope_for_another_contract_or_operation_is_refused() {
        let endpoint = <dyn Greeter as Contract>::endpoint(Arc::new(Polite));
        let envelope = |contract: &str, operation: &str| Envelope {
            contract: contract.parse().expect("a contract"),
            operation: operation.parse().expect("an operation"),
            call: call(),
            input: serde_json::json!({ "name": "Ana" }),
        };
        let code = |envelope| {
            let answer = now(endpoint.call(envelope, &mut NoPieces));
            answer.expect_err("a refusal").code.into_owned()
        };
        assert_eq!(
            code(envelope("example.greeter@2", "greet")),
            "unknown_contract"
        );
        assert_eq!(
            code(envelope("example.greeter@1", "wave")),
            "unknown_operation"
        );
        let mut bad_input = envelope("example.greeter@1", "greet");
        bad_input.input = Value::Null;
        assert_eq!(code(bad_input), "bad_input");
    }

    #[test]
    fn a_contract_describes_its_operations() {
        let operations = <dyn Greeter as Contract>::operations();
        assert_eq!(operations.len(), 2);
        assert_eq!(operations[1].name.as_str(), "greet-by-post");
        assert_eq!(operations[1].resend, Resend::Never);
        let input = serde_json::to_value(&operations[0].input).expect("a schema");
        assert_eq!(input["required"], serde_json::json!(["name"]));
    }

    #[test]
    fn a_registry_gives_back_what_it_took() {
        let held = AnyContract::new::<dyn Greeter>(Arc::new(Polite));
        assert_eq!(held.contract().to_string(), "example.greeter@1");
        assert!(held.get::<dyn Greeter>().is_some());
    }

    contract! {
        /// Spells words.
        trait Speller = "example.speller" @ 1, Contribution {
            /// One letter at a time, then the whole word.
            fn spell(Greet) -> Greeting as "spell", resend Never, pieces char;
        }
    }

    /// Spells the name, and stops when the caller is gone.
    struct Teacher;

    #[async_trait]
    impl Speller for Teacher {
        async fn spell(
            &self,
            _: &Call,
            input: Greet,
            pieces: &mut dyn Pieces<char>,
        ) -> Answer<Greeting> {
            for letter in input.name.chars() {
                pieces.piece(letter).await?;
            }
            Ok(Greeting { text: input.name })
        }
    }

    #[test]
    fn pieces_arrive_in_order_before_the_answer_in_both_forms() {
        let direct = AnyContract::new::<dyn Speller>(Arc::new(Teacher));
        let direct = direct.get::<dyn Speller>().expect("the same contract");
        let endpoint = <dyn Speller as Contract>::endpoint(Arc::new(Teacher));
        let remote = <dyn Speller as Contract>::remote(endpoint);
        for speller in [direct, remote] {
            let mut letters: Vec<char> = Vec::new();
            let answer = now(speller.spell(&call(), ana(), &mut letters));
            assert_eq!(answer.expect("a word").text, "Ana");
            assert_eq!(letters, ['A', 'n', 'a']);
        }
        let operations = <dyn Speller as Contract>::operations();
        assert!(operations[0].pieces);
        let piece = serde_json::to_value(&operations[0].piece).expect("a schema");
        assert_eq!(piece["type"], "string");
        assert_eq!(<dyn Greeter as Contract>::operations()[0].piece, None);
    }

    /// Hangs up after the first piece.
    struct Impatient;

    #[async_trait]
    impl Pieces<char> for Impatient {
        async fn piece(&mut self, _: char) -> Answer<()> {
            Err(CallError::permanent("gone", "the caller hung up"))
        }
    }

    #[test]
    fn a_caller_that_is_gone_stops_the_pieces() {
        let endpoint = <dyn Speller as Contract>::endpoint(Arc::new(Teacher));
        let remote = <dyn Speller as Contract>::remote(endpoint);
        let stopped = now(remote.spell(&call(), ana(), &mut Impatient));
        assert_eq!(stopped.expect_err("hung up").code, "gone");
    }

    #[test]
    fn an_envelope_with_a_credential_is_refused() {
        let sound = serde_json::json!({
            "contract": "example.greeter@1",
            "operation": "greet",
            "call": { "id": Uuid::nil(), "deadline": "1970-01-01T00:00:00Z" },
            "input": { "name": "Ana" },
        });
        assert!(serde_json::from_value::<Envelope>(sound.clone()).is_ok());
        let mut beside = sound.clone();
        beside["credentials"] = serde_json::json!({ "apiKey": "made-up-key" });
        assert!(serde_json::from_value::<Envelope>(beside).is_err());
        let mut inside = sound;
        inside["call"]["credentials"] = serde_json::json!({ "apiKey": "made-up-key" });
        assert!(serde_json::from_value::<Envelope>(inside).is_err());
    }

    #[test]
    fn an_operation_named_like_a_member_of_every_object_is_unknown() {
        let endpoint = <dyn Greeter as Contract>::endpoint(Arc::new(Polite));
        for name in ["constructor", "prototype"] {
            let envelope = Envelope {
                contract: <dyn Greeter as Contract>::CONTRACT,
                operation: name.parse().expect("an operation name"),
                call: call(),
                input: serde_json::json!({ "name": "Ana" }),
            };
            let refused = now(endpoint.call(envelope, &mut NoPieces)).expect_err(name);
            assert_eq!(refused.code, "unknown_operation");
        }
    }

    #[test]
    fn a_contract_reference_reads_and_writes_as_text() {
        let read: ContractRef = "search.property@2".parse().expect("a contract");
        assert_eq!(read.to_string(), "search.property@2");
        assert_eq!(read.provider_variable(), "PINLER_SEARCH_PROPERTY_PROVIDER");
        for bad in ["search", "search@", "search@0", "Search@1", "search@one"] {
            assert!(bad.parse::<ContractRef>().is_err(), "{bad}");
        }
    }
}
