import { and, inArray, sql } from 'drizzle-orm';
import type { ResearchDatabase } from './database.js';
import { openPitchStates } from './pitches.js';
import { mentionPitches } from './schema.js';

type Transaction = Parameters<Parameters<ResearchDatabase['db']['transaction']>[0]>[0];

// A write still waiting in the queue would only spend tokens on a text nobody reads, so it fails with the reason. A
// write already running is left to finish: it saves nothing over a pitch that moved on.
export function cancelQueuedWrite(reason: string) {
  const queued = sql`${mentionPitches.writeState} = 'queued'`;
  return {
    writeState: sql`case when ${queued} then 'failed' else ${mentionPitches.writeState} end`,
    writeError: sql`case when ${queued} then ${reason} else ${mentionPitches.writeError} end`,
    writeFinishedAt: sql`case when ${queued} then now() else ${mentionPitches.writeFinishedAt} end`,
  };
}

export const skippedBeforeWriting = 'The pitch was skipped before writing started, so nothing was written.';

// A prospect that is skipped, by hand, by a block or by the targeting, takes its draft and approved pitches with it,
// so none of them can still be sent.
export async function skipOpenPitches(tx: Transaction, prospectIds: string[], reason: string) {
  if (!prospectIds.length) return;
  await tx.update(mentionPitches).set({ state: 'skipped', skipReason: reason, updatedAt: new Date(),
    ...cancelQueuedWrite(skippedBeforeWriting) })
    .where(and(inArray(mentionPitches.prospectId, prospectIds), inArray(mentionPitches.state, openPitchStates)));
}
