// SPDX-License-Identifier: Apache-2.0
//! A server of the demo gets requests only once each workspace of the demo was filled for the first time, so nobody
//! opens an empty demo. The fill is an order of the host, and a done order stays in its table, so a server that starts
//! again over a demo filled before is ready at once.

use std::sync::atomic::{AtomicBool, Ordering};

use ever_pinler_core::async_trait;
use ever_pinler_core::name::WorkspaceName;
use ever_pinler_db::{Db, DbErr, workspaces};
use ever_pinler_plugin_host::demos_filled;

use crate::private::Readiness;

/// What the answer of `/ready` says until then.
const NOT_FILLED: &str = "the demo workspaces are not filled yet";

/// Whether the workspaces of the demo were filled once.
pub(crate) struct DemoFilled {
    db: Db,
    names: Vec<WorkspaceName>,
    /// Once they were, they stay so, and the database is not asked again.
    is_filled: AtomicBool,
}

impl DemoFilled {
    pub(crate) const fn new(db: Db, names: Vec<WorkspaceName>) -> Self {
        Self {
            db,
            names,
            is_filled: AtomicBool::new(false),
        }
    }

    async fn filled(&self) -> Result<bool, DbErr> {
        let txn = self.db.plain_txn().await?;
        let mut demos = Vec::new();
        for name in &self.names {
            let Some(workspace) = workspaces::by_name(&txn, name).await? else {
                return Ok(false);
            };
            demos.push(workspace.id);
        }
        let filled = demos_filled(&txn, &demos).await?;
        txn.commit().await?;
        Ok(filled)
    }
}

#[async_trait]
impl Readiness for DemoFilled {
    fn name(&self) -> &'static str {
        "demo"
    }

    async fn check(&self) -> Result<(), String> {
        if self.is_filled.load(Ordering::Relaxed) {
            return Ok(());
        }
        let filled = self.filled().await;
        let filled = filled.map_err(|_| "the database does not answer".to_owned())?;
        if !filled {
            return Err(NOT_FILLED.to_owned());
        }
        self.is_filled.store(true, Ordering::Relaxed);
        Ok(())
    }
}
