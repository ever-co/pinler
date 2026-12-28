// SPDX-License-Identifier: Apache-2.0
//! A transaction that one module began and the service of another one works in.

use std::any::Any;

/// A running transaction, as a contract knows it.
///
/// Some answers are only right when they hold together with a change of the caller: a place that is taken exactly when the
/// run behind it is stored. Such an operation of a service takes the transaction of its caller, see
/// [`contract!`](crate::contract!). A contract knows no database, so this type says nothing about one: the caller hands its
/// transaction over, and the module behind the service gets its own type back from the database crate.
pub trait Transaction: Any + Send + Sync {}
