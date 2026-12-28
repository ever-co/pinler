import { createHash, randomBytes } from 'node:crypto';
import { BadRequestException, Inject, Injectable, NotFoundException } from '@nestjs/common';
import { and, desc, eq, sql } from 'drizzle-orm';
import { isUUID } from 'class-validator';
import { BrowserAuth } from './browser-auth.js';
import { ResearchDatabase } from './database.js';
import { authUser, integrationKeys } from './auth-schema.js';

export type IntegrationKeyScope = typeof integrationKeys.$inferSelect.scope;

const fields = {
  id: integrationKeys.id, name: integrationKeys.name, scope: integrationKeys.scope,
  createdAt: integrationKeys.createdAt, expiresAt: integrationKeys.expiresAt, revokedAt: integrationKeys.revokedAt,
};
const fingerprint = (key: string) => createHash('sha256').update(key).digest('hex');

@Injectable()
export class IntegrationKeys {
  constructor(@Inject(ResearchDatabase) private readonly database: ResearchDatabase,
    @Inject(BrowserAuth) private readonly browser: BrowserAuth) {}

  list(userId: string) {
    return this.database.db.select(fields).from(integrationKeys).where(eq(integrationKeys.userId, userId))
      .orderBy(desc(integrationKeys.createdAt), desc(integrationKeys.id));
  }

  async create(userId: string, body: Record<string, unknown>) {
    const name = typeof body.name === 'string' ? body.name.trim() : '';
    const { scope, expiresInDays = 90 } = body;
    if (!name || name.length > 80 || name.includes('\0') || (scope !== 'read' && scope !== 'research') ||
      typeof expiresInDays !== 'number' || !Number.isInteger(expiresInDays) || expiresInDays < 1 || expiresInDays > 365)
      throw new BadRequestException('Enter a name of 1–80 characters, a read or research scope and 1–365 days.');
    const key = 'pnl_' + randomBytes(32).toString('base64url');
    const [record] = await this.database.db.insert(integrationKeys).values({
      userId, tenant: this.browser.tenantFor(userId), name, scope, digest: fingerprint(key),
      expiresAt: sql`now() + ${expiresInDays} * interval '24 hours'`,
    }).returning(fields);
    return { key, record };
  }

  async revoke(userId: string, id: unknown) {
    if (typeof id !== 'string' || !isUUID(id, '4')) throw new BadRequestException('Supply an integration key identifier.');
    const rows = await this.database.db.update(integrationKeys).set({
      revokedAt: sql`coalesce(${integrationKeys.revokedAt}, now())`,
    }).where(and(eq(integrationKeys.userId, userId), eq(integrationKeys.id, id))).returning({ id: integrationKeys.id });
    if (!rows.length) throw new NotFoundException('Integration key not found.');
    return { status: true };
  }

  async lookup(key: string) {
    if (!/^pnl_[A-Za-z0-9_-]{43}$/.test(key)) return null;
    const [record] = await this.database.db.select({
      userId: integrationKeys.userId, tenant: integrationKeys.tenant, scope: integrationKeys.scope,
      active: sql<boolean>`${integrationKeys.revokedAt} is null and ${integrationKeys.expiresAt} > now() and ${authUser.emailVerified}`,
    }).from(integrationKeys).innerJoin(authUser, eq(authUser.id, integrationKeys.userId))
      .where(eq(integrationKeys.digest, fingerprint(key)));
    if (!record) return null;
    if (!record.active || this.browser.tenantFor(record.userId) !== record.tenant) return { active: false as const };
    return { active: true as const, tenant: record.tenant, scope: record.scope };
  }
}
