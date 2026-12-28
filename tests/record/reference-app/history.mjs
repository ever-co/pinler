// SPDX-License-Identifier: Apache-2.0
// Moves parts of the example back in time. The old API stamps everything with the current time, so a history of weeks
// and a follow-up that is due can only be made in its database, while the app is stopped. Run in apps/api of the old code:
//   node history.mjs <database folder>
import { createRequire } from 'node:module';
import { pathToFileURL } from 'node:url';
import { join } from 'node:path';
import { quietSite } from './mentions.mjs';

const require = createRequire(join(process.cwd(), 'package.json'));
const { PGlite } = await import(pathToFileURL(require.resolve('@electric-sql/pglite')).href);
const database = new PGlite(process.argv[2]);
const days = "split_part(request_key, ':', 3)::int";
const moveRuns = `
  with example as (
    select id, make_interval(days => ${days}) as age from research_runs
    where request_key like 'user:example:%' and ${days} > 0 and created_at > now() - interval '1 day'
  )
  update research_runs set created_at = created_at - age, started_at = started_at - age, completed_at = completed_at - age
  from example where research_runs.id = example.id`;
const quietThread = `select thread.id from outreach_threads thread join mention_prospects prospect on prospect.id = thread.prospect_id
  where prospect.host = $1`;
const agePitch = `update mention_pitches set sent_at = sent_at - interval '9 days' where thread_id in (${quietThread})`;
const ageThread = `update outreach_threads set created_at = created_at - interval '9 days',
  last_outgoing_at = last_outgoing_at - interval '9 days' where id in (${quietThread})`;
try {
  const moved = await database.query(moveRuns);
  await database.query(agePitch, [quietSite]);
  await database.query(ageThread, [quietSite]);
  console.info('Moved ' + moved.affectedRows + ' runs back in time.');
} catch (error) {
  // The error of the library carries its whole source file, so only its message is shown.
  console.error(error.message);
  process.exitCode = 1;
} finally {
  await database.close();
}
