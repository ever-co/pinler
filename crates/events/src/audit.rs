// SPDX-License-Identifier: Apache-2.0
//! The record of who changed what.

use std::sync::Arc;

use ever_pinler_core::async_trait;
use ever_pinler_core::id::{KeyId, PersonId};
use ever_pinler_core::name::{AuditType, ModuleId};
use ever_pinler_core::principal::{Caller, CallerKind, Principal};
use ever_pinler_db::{DbErr, Txn};
use serde_json::{Map, Value};
use uuid::Uuid;

/// A type of entry a module writes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AuditDecl {
    /// Its name.
    pub entry_type: AuditType,
    /// What happened, in words for a person.
    pub title: String,
}

impl AuditDecl {
    /// A type of entry.
    #[must_use]
    pub fn new(entry_type: AuditType, title: impl Into<String>) -> Self {
        Self {
            entry_type,
            title: title.into(),
        }
    }
}

/// Who changed something.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Actor {
    /// The platform on its own: a job, a task, a consumer.
    Platform,
    /// Someone who called.
    Caller {
        /// What kind of caller.
        kind: CallerKind,
        /// The person, when there is one.
        person: Option<PersonId>,
        /// The key, when it was one a person made.
        key: Option<KeyId>,
    },
}

impl Actor {
    /// Who called.
    #[must_use]
    pub fn of(principal: &Principal) -> Self {
        let key = match &principal.caller {
            Caller::IntegrationKey { id, .. } => Some(*id),
            _ => None,
        };
        Self::Caller {
            kind: principal.kind(),
            person: principal.person().map(|person| person.id),
            key,
        }
    }
}

/// The way a change came in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Door {
    /// The API, the web app included.
    Api,
    /// An agent tool.
    Tool,
    /// Work of the platform itself.
    Platform,
}

/// One entry. It belongs to the workspace of the transaction it is written in.
#[derive(Debug, Clone, PartialEq)]
pub struct AuditEntry {
    /// Its type.
    pub entry_type: AuditType,
    /// Who.
    pub actor: Actor,
    /// From where.
    pub door: Door,
    /// The record that changed.
    pub record: Option<Uuid>,
    /// What else there is to say, without secrets and without personal data.
    pub details: Map<String, Value>,
}

impl AuditEntry {
    /// An entry about a change of the platform itself.
    #[must_use]
    pub fn by_platform(entry_type: AuditType) -> Self {
        Self {
            entry_type,
            actor: Actor::Platform,
            door: Door::Platform,
            record: None,
            details: Map::new(),
        }
    }

    /// An entry about a change somebody asked for.
    #[must_use]
    pub fn by_caller(entry_type: AuditType, principal: &Principal, door: Door) -> Self {
        Self {
            entry_type,
            actor: Actor::of(principal),
            door,
            record: None,
            details: Map::new(),
        }
    }

    /// About this record.
    #[must_use]
    pub const fn about(mut self, record: Uuid) -> Self {
        self.record = Some(record);
        self
    }

    /// With one more detail.
    #[must_use]
    pub fn detail(mut self, name: &str, value: impl Into<Value>) -> Self {
        self.details.insert(name.to_owned(), value.into());
        self
    }
}

/// The table of entries, as the rest of the host sees it.
#[async_trait]
pub trait AuditLog: Send + Sync {
    /// Writes an entry inside the transaction of the change.
    async fn write(&self, txn: &Txn, module: &ModuleId, entry: AuditEntry) -> Result<(), DbErr>;
}

/// The record as one module sees it: only with the types it declares. Any other type is refused.
#[derive(Clone)]
pub struct ModuleAudit {
    log: Arc<dyn AuditLog>,
    module: ModuleId,
    declared: Arc<[AuditType]>,
}

impl ModuleAudit {
    /// The record of a module with these types.
    #[must_use]
    pub fn new(log: Arc<dyn AuditLog>, module: ModuleId, declared: Vec<AuditType>) -> Self {
        Self {
            log,
            module,
            declared: declared.into(),
        }
    }

    /// Writes an entry inside the transaction of the change.
    pub async fn write(&self, txn: &Txn, entry: AuditEntry) -> Result<(), DbErr> {
        if !self.declared.contains(&entry.entry_type) {
            let (module, entry_type) = (&self.module, &entry.entry_type);
            let undeclared = format!("{module} declares no audit entry {entry_type}");
            return Err(DbErr::Custom(undeclared));
        }
        self.log.write(txn, &self.module, entry).await
    }
}

impl std::fmt::Debug for ModuleAudit {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "ModuleAudit({})", self.module)
    }
}
