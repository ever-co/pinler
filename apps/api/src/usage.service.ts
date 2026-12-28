import { Inject, Injectable } from '@nestjs/common';
import { and, eq, lte, sql } from 'drizzle-orm';
import { ResearchDatabase } from './database.js';
import { monthlyUsage } from './schema.js';

type Transaction = Parameters<Parameters<ResearchDatabase['db']['transaction']>[0]>[0];

@Injectable()
export class UsageService {
  private readonly caps = new Map<string, number>();

  constructor(@Inject(ResearchDatabase) private readonly storage: ResearchDatabase) {
    const source = process.env.PINLER_METERED_RUN_LIMITS;
    if (!source) return;
    let input: unknown;
    try { input = JSON.parse(source); } catch { /* validated below */ }
    if (!input || typeof input !== 'object' || Array.isArray(input)) throw new Error('Invalid PINLER_METERED_RUN_LIMITS.');
    for (const [tenant, limit] of Object.entries(input)) {
      if ((tenant !== '*' && !/^(?:[a-z0-9][a-z0-9-]{0,79}|user:[a-f0-9-]{36})$/.test(tenant)) || typeof limit !== 'number' ||
        !Number.isSafeInteger(limit) || limit < 0 || limit > 2147483646) throw new Error('Invalid PINLER_METERED_RUN_LIMITS entry.');
      this.caps.set(tenant, limit);
    }
  }

  private limit(tenant: string) { return this.caps.get(tenant) ?? this.caps.get('*') ?? null; }

  async read(tenant: string) {
    const month = new Date().toISOString().slice(0, 7);
    const [entry] = await this.storage.db.select().from(monthlyUsage)
      .where(and(eq(monthlyUsage.tenant, tenant), eq(monthlyUsage.month, month)));
    const meteredRuns = entry?.meteredRuns ?? 0;
    const reservedUnits = meteredRuns + (entry?.additionalUnits ?? 0);
    const limit = this.limit(tenant);
    return { month, meteredRuns, reservedUnits, limit, remaining: limit === null ? null : Math.max(0, limit - reservedUnits) };
  }

  // Must share the job claim transaction. On failure, the job has not contacted its provider.
  async reserve(tx: Transaction, tenant: string, units: number) {
    const month = new Date().toISOString().slice(0, 7);
    const limit = this.limit(tenant);
    if (units > (limit ?? 2147483646)) return false;
    await tx.insert(monthlyUsage).values({ tenant, month }).onConflictDoNothing();
    const [updated] = await tx.update(monthlyUsage).set({ meteredRuns: sql`${monthlyUsage.meteredRuns} + 1`,
      additionalUnits: sql`${monthlyUsage.additionalUnits} + ${units - 1}` })
      .where(and(eq(monthlyUsage.tenant, tenant), eq(monthlyUsage.month, month),
        lte(sql`${monthlyUsage.meteredRuns}::bigint + ${monthlyUsage.additionalUnits}`, (limit ?? 2147483646) - units)))
      .returning({ month: monthlyUsage.month });
    return updated !== undefined;
  }
}
