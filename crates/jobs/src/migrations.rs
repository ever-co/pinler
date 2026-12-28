// SPDX-License-Identifier: Apache-2.0
//! What the migrations of a module do with the table of jobs.

use ever_pinler_core::name::{JobKind, ModuleId};
use ever_pinler_db::DbErr;
use sea_orm::ConnectionTrait as _;
use sea_orm_migration::SchemaManager;

/// Queues a job about each record a query names, inside a migration that leaves work behind. The query gives the
/// workspace and the record, which is the key of the job too. A database without the table of jobs, as the tests of one
/// module have, gets none.
pub async fn queue_about_each(
    manager: &SchemaManager<'_>,
    module: &ModuleId,
    kind: &JobKind,
    records: &str,
) -> Result<(), DbErr> {
    if !manager.has_table("host_jobs").await? {
        return Ok(());
    }
    let queue = format!(
        "INSERT INTO host_jobs (id, module, kind, workspace_id, record, only_one, state, available_at, turn, \
           attempt, told, queued_at) \
         SELECT gen_random_uuid(), '{module}', '{kind}', workspace, record, \
           '{module}/{kind}/' || workspace || '/' || record, 'queued', now(), 0, 0, 0, now() \
         FROM ({records}) AS found (workspace, record) \
         ON CONFLICT (only_one) DO NOTHING"
    );
    let done = manager.get_connection().execute_unprepared(&queue).await?;
    tracing::info!(%module, %kind, queued = done.rows_affected(), "a migration queued jobs");
    Ok(())
}
