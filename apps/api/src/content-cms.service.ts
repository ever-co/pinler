import { randomUUID } from 'node:crypto';
import { BadRequestException, ConflictException, Inject, Injectable, NotFoundException } from '@nestjs/common';
import { and, asc, count, desc, eq, isNull } from 'drizzle-orm';
import { CmsError, ghostClient, ghostKeyValid, wordpressClient, type CmsClient } from '@ever-pinler/providers';
import { privateHostsAllowed } from './content-webhooks.service.js';
import { CredentialVault } from './credential-vault.js';
import { ResearchDatabase } from './database.js';
import type { ContentCmsConnectionDto, ContentCmsConnectionUpdateDto } from './dto.js';
import { ResearchService, type Page } from './research.service.js';
import { contentArticles, contentCmsConnections, contentCmsSyncs, type ContentEvent } from './schema.js';

type Transaction = Parameters<Parameters<ResearchDatabase['db']['transaction']>[0]>[0];
export type ConnectionRow = typeof contentCmsConnections.$inferSelect;
type SyncRow = typeof contentCmsSyncs.$inferSelect;
type Credentials = Record<string, string>;

const maxConnections = 10;
export const cmsVaultProvider = 'content-cms';
export const cmsRemovedMessage = 'The connection was removed.';

function connectionView(row: ConnectionRow) {
  const { credentials: _credentials, projectId: _project, removedAt: _removed, ...view } = row;
  return view;
}

export function cmsSyncView(row: SyncRow, articleTitle: string) {
  const { lease: _lease, ...view } = row;
  return { ...view, articleTitle };
}

// The address the site answers on, kept with its folder for a site installed in one, without a trailing slash.
function siteAddress(value: string) {
  let url: URL;
  try {
    url = new URL(value);
  } catch {
    throw new BadRequestException('Enter the full address of the site, starting with https://.');
  }
  const secure = url.protocol === 'https:';
  const localPlainHttp = url.protocol === 'http:' && privateHostsAllowed();
  if (!secure && !localPlainHttp) throw new BadRequestException('The site address must start with https://.');
  const carriesLogin = url.username !== '' || url.password !== '';
  if (carriesLogin) throw new BadRequestException('Leave the user name and password out of the address.');
  const extra = url.search !== '' || url.hash !== '';
  if (extra) throw new BadRequestException('Leave the part after ? or # out of the site address.');
  return url.origin + url.pathname.replace(/\/+$/, '');
}

// What each kind needs to sign in. Only the WordPress user name is shown again; the rest stays sealed.
function credentialsFor(kind: ConnectionRow['kind'], input: { user?: string; password?: string; key?: string }):
  { login: string | null; credentials: Credentials } {
  if (kind === 'ghost') {
    const key = input.key ?? '';
    if (!ghostKeyValid(key)) {
      throw new BadRequestException('Paste the Admin API key of a Ghost custom integration: two parts joined by a colon.');
    }
    return { login: null, credentials: { key } };
  }
  const user = input.user ?? '';
  const password = (input.password ?? '').trim();
  if (!user || !password) {
    throw new BadRequestException('Enter the WordPress user name and an application password made for Pinler.');
  }
  return { login: user, credentials: { user, password } };
}

export function cmsClient(row: ConnectionRow, credentials: Credentials, signal?: AbortSignal): CmsClient {
  const options = { allowPrivate: privateHostsAllowed(), signal };
  if (row.kind === 'ghost') return ghostClient(row.siteUrl, credentials.key!, options);
  return wordpressClient(row.siteUrl, { user: credentials.user!, password: credentials.password! }, options);
}

// Queued with the change. A sync brings the post in line with the article as it is when it runs, so a sync still
// waiting for the same connection covers the new change too and only moves up.
export async function queueCmsSyncs(tx: Transaction, projectId: string, articleId: string, event: ContentEvent,
  revision: number | null) {
  const connections = await tx.select({ id: contentCmsConnections.id }).from(contentCmsConnections).where(and(
    eq(contentCmsConnections.projectId, projectId), eq(contentCmsConnections.enabled, true),
    isNull(contentCmsConnections.removedAt)));
  const now = new Date();
  for (const connection of connections) {
    const waiting = await tx.update(contentCmsSyncs)
      .set({ event, revision, attempts: 0, error: null, availableAt: now, updatedAt: now })
      .where(and(eq(contentCmsSyncs.connectionId, connection.id), eq(contentCmsSyncs.articleId, articleId),
        eq(contentCmsSyncs.state, 'queued')))
      .returning({ id: contentCmsSyncs.id });
    if (waiting.length) continue;
    await tx.insert(contentCmsSyncs).values({ connectionId: connection.id, articleId, event, revision });
  }
}

@Injectable()
export class ContentCmsService {
  constructor(@Inject(ResearchDatabase) private readonly storage: ResearchDatabase,
    @Inject(ResearchService) private readonly research: ResearchService,
    @Inject(CredentialVault) private readonly vault: CredentialVault) {}
  private get db() { return this.storage.db; }

  private async connection(tenant: string, projectId: string, connectionId: string) {
    await this.research.project(tenant, projectId);
    const [row] = await this.db.select().from(contentCmsConnections).where(and(
      eq(contentCmsConnections.projectId, projectId), eq(contentCmsConnections.id, connectionId),
      isNull(contentCmsConnections.removedAt)));
    if (!row) throw new NotFoundException('Connection was not found.');
    return row;
  }

  credentials(row: ConnectionRow, tenant: string) {
    return this.vault.open(row.credentials, tenant, cmsVaultProvider, row.id);
  }

  async list(tenant: string, projectId: string) {
    await this.research.project(tenant, projectId);
    const rows = await this.db.select().from(contentCmsConnections).where(and(
      eq(contentCmsConnections.projectId, projectId), isNull(contentCmsConnections.removedAt)))
      .orderBy(asc(contentCmsConnections.createdAt), asc(contentCmsConnections.id));
    return rows.map(connectionView);
  }

  async create(tenant: string, projectId: string, input: ContentCmsConnectionDto) {
    await this.research.project(tenant, projectId);
    const siteUrl = siteAddress(input.siteUrl);
    const { login, credentials } = credentialsFor(input.kind, input);
    const [kept] = await this.db.select({ total: count() }).from(contentCmsConnections)
      .where(and(eq(contentCmsConnections.projectId, projectId), isNull(contentCmsConnections.removedAt)));
    if (kept!.total >= maxConnections) {
      throw new ConflictException('A project keeps at most ' + maxConnections + ' connections. Remove one first.');
    }
    const id = randomUUID();
    const sealed = this.vault.seal(credentials, tenant, cmsVaultProvider, id);
    const [row] = await this.db.insert(contentCmsConnections).values({ id, projectId, kind: input.kind, siteUrl, login,
      credentials: sealed, publishAs: input.publishAs ?? 'publish' }).returning();
    return connectionView(row!);
  }

  // New credentials replace the old ones on the same connection, so the posts Pinler made keep being updated.
  async update(tenant: string, projectId: string, connectionId: string, input: ContentCmsConnectionUpdateDto) {
    const row = await this.connection(tenant, projectId, connectionId);
    const changes: Partial<typeof contentCmsConnections.$inferInsert> = { updatedAt: new Date() };
    if (input.enabled !== undefined) changes.enabled = input.enabled;
    if (input.publishAs !== undefined) changes.publishAs = input.publishAs;
    const replacesCredentials = input.user !== undefined || input.password !== undefined || input.key !== undefined;
    if (replacesCredentials) {
      // A new WordPress password alone keeps the user name already saved.
      const replacement = { ...input };
      const keepsUser = replacement.user === undefined && row.login !== null;
      if (keepsUser) replacement.user = row.login!;
      const { login, credentials } = credentialsFor(row.kind, replacement);
      changes.login = login;
      changes.credentials = this.vault.seal(credentials, tenant, cmsVaultProvider, row.id);
    }
    const [saved] = await this.db.update(contentCmsConnections).set(changes)
      .where(eq(contentCmsConnections.id, row.id)).returning();
    return connectionView(saved!);
  }

  // Syncs still waiting are dropped with the reason. Past syncs stay readable, and the posts stay on the site.
  async remove(tenant: string, projectId: string, connectionId: string) {
    const row = await this.connection(tenant, projectId, connectionId);
    const removed = await this.db.transaction(async tx => {
      const now = new Date();
      const [saved] = await tx.update(contentCmsConnections).set({ removedAt: now, enabled: false, updatedAt: now })
        .where(eq(contentCmsConnections.id, row.id)).returning();
      await tx.update(contentCmsSyncs).set({ state: 'failed', error: cmsRemovedMessage, updatedAt: now })
        .where(and(eq(contentCmsSyncs.connectionId, row.id), eq(contentCmsSyncs.state, 'queued')));
      return saved!;
    });
    return connectionView(removed);
  }

  async check(tenant: string, projectId: string, connectionId: string) {
    const row = await this.connection(tenant, projectId, connectionId);
    const client = cmsClient(row, this.credentials(row, tenant));
    try {
      const account = await client.check();
      if (!account.canPublish) {
        return { ok: false, message: 'The account ' + account.name + ' cannot publish posts on ' + row.siteUrl + '. '
          + 'Give it the Author role or higher, or connect another account.' };
      }
      return { ok: true, message: 'Pinler can publish to ' + row.siteUrl + ' as ' + account.name + '.' };
    } catch (error) {
      if (error instanceof CmsError) return { ok: false, message: error.message };
      throw error;
    }
  }

  async syncs(tenant: string, projectId: string, connectionId: string, page: Page) {
    const row = await this.connection(tenant, projectId, connectionId);
    const rows = await this.db.select({ sync: contentCmsSyncs, title: contentArticles.title }).from(contentCmsSyncs)
      .innerJoin(contentArticles, eq(contentArticles.id, contentCmsSyncs.articleId))
      .where(eq(contentCmsSyncs.connectionId, row.id))
      .orderBy(desc(contentCmsSyncs.createdAt), desc(contentCmsSyncs.id)).limit(page.limit).offset(page.offset);
    return rows.map(({ sync, title }) => cmsSyncView(sync, title));
  }

  // Runs a sync again from a fresh set of attempts, for example once the credentials are replaced.
  async retry(tenant: string, projectId: string, syncId: string) {
    await this.research.project(tenant, projectId);
    const [found] = await this.db.select({ sync: contentCmsSyncs, connection: contentCmsConnections,
      title: contentArticles.title }).from(contentCmsSyncs)
      .innerJoin(contentCmsConnections, eq(contentCmsConnections.id, contentCmsSyncs.connectionId))
      .innerJoin(contentArticles, eq(contentArticles.id, contentCmsSyncs.articleId))
      .where(and(eq(contentCmsSyncs.id, syncId), eq(contentCmsConnections.projectId, projectId),
        isNull(contentCmsConnections.removedAt)));
    if (!found) throw new NotFoundException('Sync was not found.');
    if (found.sync.state === 'sending') {
      throw new ConflictException('Pinler is updating the site right now. Read it again in a moment.');
    }
    if (!found.connection.enabled) throw new ConflictException('Turn the connection on before sending this again.');
    const now = new Date();
    const [saved] = await this.db.update(contentCmsSyncs).set({ state: 'queued', attempts: 0, availableAt: now,
      error: null, lease: null, updatedAt: now })
      .where(and(eq(contentCmsSyncs.id, syncId), eq(contentCmsSyncs.state, found.sync.state))).returning();
    if (!saved) throw new ConflictException('The sync changed meanwhile. Read it again.');
    return cmsSyncView(saved, found.title);
  }
}
