import { BadRequestException, ConflictException, Inject, Injectable, NotFoundException, ServiceUnavailableException } from '@nestjs/common';
import { and, eq } from 'drizzle-orm';
import { describeProvider, describeWriter, hasWriter, listProviders, listWriters, propertyCoversDomain,
  searchConsoleProperty, type AccountContext } from '@ever-pinler/providers';
import { CredentialVault } from './credential-vault.js';
import { isPersonalTenant } from './account-tenant.js';
import { ResearchDatabase } from './database.js';
import type { ProviderPatchDto } from './dto.js';
import { providerConnections } from './schema.js';
import { isFQDN } from 'class-validator';

export type Connection = typeof providerConnections.$inferSelect;
type Transaction = Parameters<Parameters<ResearchDatabase['db']['transaction']>[0]>[0];
export type ConnectionReader = Pick<Transaction, 'select'>;

export function whereConnection(tenant: string, providerId: string) {
  return and(eq(providerConnections.tenant, tenant), eq(providerConnections.providerId, providerId));
}
export function googleProvider(id: string) { return id === 'google-analytics' || id === 'search-console'; }

// A writing model keeps its key in the same sealed settings as a research provider.
function describeConnection(id: string, context: AccountContext) {
  if (hasWriter(id)) return describeWriter(id, context);
  return describeProvider(id, context);
}

function validateGoogleProperty(id: string, credentials: Record<string, string>) {
  if (!googleProvider(id)) return;
  const { domain, siteUrl, propertyId } = credentials;
  if (domain && !isFQDN(domain)) throw new BadRequestException('Provide a valid bare project domain.');
  if (propertyId && !/^\d{1,20}$/.test(propertyId)) throw new BadRequestException('Provide a numeric GA4 property ID.');
  if (!siteUrl) return;
  const property = searchConsoleProperty(siteUrl);
  if (!property || !isFQDN(property.domain) || (domain && !propertyCoversDomain(property, domain.toLowerCase()))) {
    throw new BadRequestException('The Search Console property must cover the configured project domain.');
  }
}

@Injectable()
export class ConnectionsService {
  constructor(@Inject(ResearchDatabase) readonly storage: ResearchDatabase, @Inject(CredentialVault) readonly vault: CredentialVault) {}

  manifest(tenant: string, providerId: string) {
    const known = hasWriter(providerId) || listProviders({ tenantId: tenant }).some(p => p.id === providerId);
    if (!known) throw new NotFoundException('Provider was not found.');
    return describeConnection(providerId, { tenantId: tenant });
  }
  async row(tenant: string, providerId: string, db: ConnectionReader = this.storage.db) {
    const [row] = await db.select().from(providerConnections).where(whereConnection(tenant, providerId));
    return row;
  }
  async locked(tx: Transaction, tenant: string, providerId: string) {
    await tx.insert(providerConnections).values({ tenant, providerId }).onConflictDoNothing();
    const [row] = await tx.select().from(providerConnections).where(whereConnection(tenant, providerId)).for('update');
    return row!;
  }
  unseal(row: Connection | undefined) {
    return row?.sealedCredentials ? this.vault.open(row.sealedCredentials, row.tenant, row.providerId, 'credentials') : undefined;
  }
  effectiveCredentials(tenant: string, row?: Connection) {
    return this.unseal(row) ?? (isPersonalTenant(tenant) ? {} : undefined);
  }
  private context(tenant: string, row?: Connection): AccountContext {
    return { tenantId: tenant, credentials: this.effectiveCredentials(tenant, row) };
  }
  private withActivation<T extends { configured: boolean }>(descriptor: T, row?: Connection) {
    const enabled = row?.enabled ?? true;
    return { ...descriptor, enabled, configured: enabled && descriptor.configured };
  }
  private descriptor(tenant: string, id: string, row?: Connection) {
    return this.withActivation(describeProvider(id, this.context(tenant, row)), row);
  }
  private writerDescriptor(tenant: string, id: string, row?: Connection) {
    return this.withActivation(describeWriter(id, this.context(tenant, row)), row);
  }
  private connectionState(tenant: string, id: string, row?: Connection) {
    return this.withActivation(describeConnection(id, this.context(tenant, row)), row);
  }
  private async settings(tenant: string) {
    const entries = await this.storage.db.select().from(providerConnections).where(eq(providerConnections.tenant, tenant));
    return new Map(entries.map(row => [row.providerId, row]));
  }
  async list(tenant: string) {
    const settings = await this.settings(tenant);
    return listProviders({ tenantId: tenant }).map(base => this.descriptor(tenant, base.id, settings.get(base.id)));
  }
  async writers(tenant: string) {
    const settings = await this.settings(tenant);
    return listWriters({ tenantId: tenant }).map(base => this.writerDescriptor(tenant, base.id, settings.get(base.id)));
  }
  // The key a writing job runs with. A disabled or unconfigured model is refused before any call.
  async writerContext(tenant: string, writerId: string): Promise<AccountContext> {
    if (!hasWriter(writerId)) throw new NotFoundException('Writing model was not found.');
    const row = await this.row(tenant, writerId);
    const { configured, name } = this.writerDescriptor(tenant, writerId, row);
    if (!configured) throw new ConflictException('Connect ' + name + ' with an API key first.');
    return this.context(tenant, row);
  }
  async view(tenant: string, providerId: string, supplied?: Connection) {
    this.manifest(tenant, providerId);
    const row = supplied ?? await this.row(tenant, providerId);
    const { enabled, configured, credentialFields } = this.connectionState(tenant, providerId, row);
    const credentials = this.unseal(row) ?? {};
    const values = Object.fromEntries(credentialFields.filter(field => !field.secret && Object.hasOwn(credentials, field.name))
      .map(field => [field.name, credentials[field.name]]));
    return { providerId, enabled, configured, configuredAt: row?.configuredAt ?? null, credentialFields,
      values, storedKeys: Object.keys(credentials).sort(), storageAvailable: this.vault.available,
      oauthAvailable: googleProvider(providerId) && this.vault.available && Boolean(process.env.PINLER_GOOGLE_OAUTH_CLIENT_ID &&
        process.env.PINLER_GOOGLE_OAUTH_CLIENT_SECRET && process.env.PINLER_GOOGLE_REDIRECT_URI) };
  }

  async patch(tenant: string, id: string, patch: ProviderPatchDto) {
    const { credentialFields } = this.manifest(tenant, id);
    const changes = Object.entries(patch.credentials ?? {});
    if (patch.enabled === undefined && !changes.length) throw new BadRequestException('Provide an activation or credential change.');
    if (changes.some(([name, value]) => !credentialFields.some(field => field.name === name)
      || (value !== null && (typeof value !== 'string' || !value.trim() || value.length > 16384 || /[\x00-\x1f\x7f]/.test(value))))) {
      throw new BadRequestException('The credential changes contain an unsupported field or invalid value.');
    }
    const row = await this.storage.db.transaction(async tx => {
      const current = await this.locked(tx, tenant, id);
      const updates: Partial<Connection> = {};
      if (patch.enabled !== undefined) updates.enabled = patch.enabled;
      if (changes.length) {
        const credentials = this.unseal(current) ?? {};
        for (const [name, value] of changes) {
          if (value === null) delete credentials[name];
          else credentials[name] = value;
        }
        validateGoogleProperty(id, credentials);
        updates.sealedCredentials = this.vault.seal(credentials, tenant, id, 'credentials');
        updates.configuredAt = new Date();
      }
      // An intervening explicit settings write invalidates an in-flight connection attempt.
      const [result] = await tx.update(providerConnections).set({ ...updates, stateHash: null, sealedVerifier: null,
        stateExpiresAt: null }).where(whereConnection(tenant, id)).returning();
      return result!;
    });
    return this.view(tenant, id, row);
  }

  async disconnect(tenant: string, id: string) {
    this.manifest(tenant, id);
    const row = await this.storage.db.transaction(async tx => {
      await this.locked(tx, tenant, id);
      const [result] = await tx.update(providerConnections).set({ enabled: false, sealedCredentials: null, configuredAt: null,
        stateHash: null, sealedVerifier: null, stateExpiresAt: null }).where(whereConnection(tenant, id)).returning();
      return result!;
    });
    return this.view(tenant, id, row);
  }

  async reserveState(tenant: string, providerId: string, stateHash: string, verifier: string, redirectUri: string, clientId: string) {
    const expiresAt = new Date(Date.now() + 600000);
    const sealedVerifier = this.vault.seal({ verifier, redirectUri, clientId }, tenant, providerId, 'oauth');
    await this.storage.db.transaction(async tx => {
      await this.locked(tx, tenant, providerId);
      await tx.update(providerConnections).set({ stateHash, sealedVerifier, stateExpiresAt: expiresAt })
        .where(whereConnection(tenant, providerId));
    });
    return expiresAt;
  }
  async consumeState(tenant: string, id: string, hash: string) {
    return this.storage.db.transaction(async tx => {
      const [row] = await tx.select().from(providerConnections).where(whereConnection(tenant, id)).for('update');
      if (!row?.sealedVerifier || row.stateHash !== hash || !row.stateExpiresAt || row.stateExpiresAt <= new Date()) {
        throw new BadRequestException('This authorization attempt has expired or is no longer valid.');
      }
      await tx.update(providerConnections).set({ sealedVerifier: null }).where(whereConnection(tenant, id));
      return this.vault.open(row.sealedVerifier, tenant, id, 'oauth');
    });
  }
  async finishState(tenant: string, id: string, hash: string, credentials: Record<string, string>) {
    const sealedCredentials = this.vault.seal(credentials, tenant, id, 'credentials');
    const [row] = await this.storage.db.update(providerConnections).set({ stateHash: null, stateExpiresAt: null,
      sealedVerifier: null, enabled: true, sealedCredentials, configuredAt: new Date() })
      .where(and(whereConnection(tenant, id), eq(providerConnections.stateHash, hash))).returning();
    if (!row) throw new ConflictException('The connection was changed during authorization. Start again.');
    return this.view(tenant, id, row);
  }
  // The tenant's own Google sign-in, else the one the operator configured. None while the connection is turned off.
  async googleCredentials(tenant: string, id: string) {
    const row = await this.row(tenant, id);
    if (row?.enabled === false) return undefined;
    return this.unseal(row) ?? configuredGoogleConnection(tenant);
  }
  async propertyCredentials(tenant: string, id: string) {
    const row = await this.row(tenant, id);
    if (row?.enabled === false) throw new ConflictException('Enable this connection before discovering its properties.');
    const credentials = this.unseal(row);
    if (credentials) return credentials;
    const configured = configuredGoogleConnection(tenant);
    if (!configured) throw new ServiceUnavailableException('Connect a Google account first.');
    return configured;
  }
}

// The Google connection an operator configured for a tenant in the environment, if any.
export function configuredGoogleConnection(tenant: string) {
  let config: Record<string, Record<string, string>> = {};
  try { config = JSON.parse(process.env.PINLER_GOOGLE_CONNECTIONS || '{}'); } catch { /* handled below */ }
  if (!config || !Object.hasOwn(config, tenant) || !config[tenant]) return undefined;
  return config[tenant]!;
}
