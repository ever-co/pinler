// SPDX-License-Identifier: Apache-2.0
//! The runs that were made for one person. When the person is erased, what they were asked for and what they found go;
//! the key, the tool and what each cost stay, because the money was spent. A run says whom it is for when another module
//! asks for it. One that somebody started on the page, or that a recipe made, names nobody and goes when its time is over.

use ever_pinler_core::async_trait;
use ever_pinler_db::TenantTxn;
use ever_pinler_module_api::{
    Erasing, ExportSink, ModuleContext, OnePerson, PersonPlan, PlanError,
};

use crate::data::run_row;
use crate::migrations::RUNS;
use crate::runs::{is_working, store};

pub(crate) struct RunsForPerson;

#[async_trait]
impl PersonPlan for RunsForPerson {
    async fn export_person(
        &self,
        _: &ModuleContext,
        txn: &TenantTxn,
        person: &OnePerson,
        sink: &mut dyn ExportSink,
    ) -> Result<(), PlanError> {
        for run in store::of_person(txn, person).await? {
            sink.row(&RUNS, run_row(&run)?).await?;
        }
        Ok(())
    }

    /// A run that goes on is paid for, so it is marked and ends without its content. Until then something of the person
    /// is left, and the host asks again.
    async fn erase_person(
        &self,
        _: &ModuleContext,
        txn: &TenantTxn,
        person: &OnePerson,
    ) -> Result<Erasing, PlanError> {
        if store::empty_of_person(txn, person).await? > 0 {
            return Ok(Erasing::More);
        }
        let left = store::of_person(txn, person).await?;
        if left.is_empty() {
            return Ok(Erasing::Done);
        }
        if left.iter().all(is_working) {
            let why =
                "a service still works for a run about this person, which ends without its answer";
            return Err(PlanError::new(why));
        }
        Ok(Erasing::More)
    }
}
