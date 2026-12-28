// SPDX-License-Identifier: Apache-2.0
//! The phrases Google suggests for a keyword. Another supplier sells the same search, so all but the call is shared.

use ever_pinler_core::contract::Answer;
use ever_pinler_plugin_api::host::HostHandle;
use ever_pinler_research_provider_api::{RunRequest, RunResult};
use ever_pinler_supplier_evidence::suggestions::Query;

use crate::search::{Deadline, submit};

pub(super) async fn run(host: &HostHandle, request: &RunRequest) -> Answer<RunResult> {
    let query = Query::read(request)?;
    let found = submit(host, &query.parameters().into(), Deadline::from_now()).await?;
    query.result(&found.data, found.archive_reads)
}
