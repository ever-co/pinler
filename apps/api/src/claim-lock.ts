import { sql } from 'drizzle-orm';
import type { ResearchDatabase } from './database.js';

type Transaction = Parameters<Parameters<ResearchDatabase['db']['transaction']>[0]>[0];

// Waits for any other transaction holding the same key, then holds it until this transaction ends. A queue read after
// it shows what that other claim committed, so two replicas never start work on the same thing at once.
export async function lockClaim(tx: Transaction, scope: string, key: string) {
  await tx.execute(sql`select pg_advisory_xact_lock(hashtext(${scope}), hashtext(${key}))`);
}
