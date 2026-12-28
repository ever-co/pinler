// SPDX-License-Identifier: Apache-2.0
//! Words somebody wrote. A mail is private, so nothing prints them: no log, no error and no failed test of a row.

use ever_pinler_mailbox_api::Attachment;
use sea_orm::{DeriveValueType, FromJsonQueryResult};
use serde::{Deserialize, Serialize};

/// Private words. Whoever prints them reads how long they are.
#[derive(Clone, PartialEq, Eq, DeriveValueType)]
pub(crate) struct Words(pub(crate) String);

impl std::fmt::Debug for Words {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "{} bytes", self.0.len())
    }
}

/// What hangs on a mail: the name, the size and the kind of each file. The contents are never read. Printing it leaves the
/// names out.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, FromJsonQueryResult)]
pub(crate) struct Attached(pub(crate) Vec<Attachment>);
