// SPDX-License-Identifier: Apache-2.0
//! The phrases Google suggests for a keyword. Another supplier sells the same search, so all but the call is shared.

use ever_pinler_core::contract::Answer;
use ever_pinler_research_provider_api::{RunRequest, RunResult};
use ever_pinler_supplier_evidence::suggestions::Query;

use crate::search::Supplier;

pub(super) async fn run(supplier: &Supplier, request: &RunRequest) -> Answer<RunResult> {
    let query = Query::read(request)?;
    let found = supplier.search(&query.parameters().into()).await?;
    query.result(&found.0, 0)
}
