// SPDX-License-Identifier: Apache-2.0
//! Two records that are kept in step: what is written on which side, and what is lost by it.
//!
//! *Theirs* is the record of the other service, *ours* the one of Pinler. What both last agreed on is remembered as a
//! mark for each field, so a change that Pinler wrote itself is no change when it comes back.
//!
//! - One side changed: the change goes across, whichever side wins.
//! - Both changed: the winner of the field decides, and the value that is written over is given back as lost.
//! - An empty field never empties a filled one. Taking a value away stays on its side and is told once.
//!
//! A field is written on one side or on none, and a second round after the writes finds nothing to do.
//!
//! What has rules of its own does not belong here: the wish to get no e-mail, and the address of a person. Of tags,
//! each one is a field: it is there or it is empty, and so both sides keep theirs.
//!
//! ```
//! use ever_pinler_field_agree::{Goes, Side, Value, Winner, agree_field};
//!
//! let mark = |value: &str| format!("mark of {value}");
//! let first = agree_field(Value::of("Ana"), Value::of("Ana"), None, Goes::BothWays(Winner::Theirs), mark);
//!
//! let second = agree_field(
//!     Value::of("Ana"),
//!     Value::of("Anna"),
//!     first.agreed.as_ref(),
//!     Goes::BothWays(Winner::Theirs),
//!     mark,
//! );
//! let write = second.write.unwrap();
//! assert_eq!((write.to, write.value, write.lost), (Side::Theirs, "Anna", None));
//! ```

mod agree;
mod tidy;

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use time::OffsetDateTime;

pub use agree::{agree_field, agree_records};
pub use tidy::tidy;

/// One of the two records.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Side {
    /// The record of the other service.
    Theirs,
    /// The record of Pinler.
    Ours,
}

/// Who decides when both sides changed since they last agreed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Winner {
    /// The other service.
    Theirs,
    /// Pinler.
    Ours,
    /// The side that changed later. When the times do not tell which one that is, the other service.
    Newer,
}

/// Which way a field goes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Goes {
    /// Both ways, with a side that wins when both changed.
    BothWays(Winner),
    /// Only from the other service to Pinler. A change here stays here.
    OnlyIn,
    /// Only from Pinler to the other service. A change there stays there, until ours changes too.
    OnlyOut,
}

/// What a side has in a field.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Value<'a> {
    /// The value. When it is nothing but spaces, the field is empty.
    pub text: &'a str,
    /// When it was changed last, where the side tells it.
    pub changed_at: Option<OffsetDateTime>,
}

impl<'a> Value<'a> {
    /// A value whose time nobody knows.
    #[must_use]
    pub const fn of(text: &'a str) -> Self {
        Self {
            text,
            changed_at: None,
        }
    }
}

/// The fields of a record that were read. An empty field stands in it; a field that was not read does not.
pub type Record<'a> = BTreeMap<&'a str, Value<'a>>;

/// What both sides last agreed on in a field, as it is stored.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Agreed {
    /// The mark of the value.
    pub mark: String,
    /// The side that took the value away since then. It was told.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub emptied: Option<Side>,
}

/// What there is to do in a field.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Agreement<'a> {
    /// What is written.
    pub write: Option<Write<'a>>,
    /// The side that took the value away, when that is new. The value stays on the other side.
    pub emptied: Option<Side>,
    /// What both agree on as soon as it is written. It is stored only then: after a write that failed, the old one
    /// leads to the same write again.
    pub agreed: Option<Agreed>,
}

/// A value and the side it is written to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Write<'a> {
    /// The side that gets the value.
    pub to: Side,
    /// The value, as the other side has it.
    pub value: &'a str,
    /// The value that is written over, when that side had changed it too.
    pub lost: Option<&'a str>,
}
