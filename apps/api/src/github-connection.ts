import { BadRequestException, Body, Controller, Delete, Get, Inject, Injectable, Put, UseGuards } from '@nestjs/common';
import { AccountRequired, OwnersOnly, Tenant, TenantGuard } from './access.js';
import { ConnectionsService, whereConnection } from './connections.service.js';
import { demoMessages, DemoUnavailable } from './demo.js';
import { GitHubConnectionDto, validate } from './dto.js';
import { GitHubAccount } from './github-account.js';
import { providerConnections } from './schema.js';

const providerId = 'github';
const fineGrainedToken = /^github_pat_/;
const classicToken = /^gh[po]_[A-Za-z0-9_]{20,250}$/;
const sendingScopes = ['public_repo', 'repo'];

// One GitHub account per workspace sends its approved entries. The token is sealed and never leaves the API.
@Injectable()
export class GitHubConnectionService {
  constructor(@Inject(ConnectionsService) private readonly connections: ConnectionsService,
    @Inject(GitHubAccount) private readonly account: GitHubAccount) {}

  async view(tenant: string) {
    const row = await this.connections.row(tenant, providerId);
    const credentials = this.connections.unseal(row);
    const connected = Boolean(credentials?.token);
    return { connected, login: credentials?.login ?? null, connectedAt: row?.configuredAt ?? null,
      storageAvailable: this.connections.vault.available };
  }

  async credentials(tenant: string) {
    const row = await this.connections.row(tenant, providerId);
    if (!row?.enabled) return null;
    const credentials = this.connections.unseal(row);
    if (!credentials?.token || !credentials.login) return null;
    return { token: credentials.token, login: credentials.login };
  }

  async connect(tenant: string, token: string) {
    if (fineGrainedToken.test(token)) {
      throw new BadRequestException('A fine-grained token cannot open pull requests on lists you do not belong to. '
        + 'Create a classic token with the public_repo scope.');
    }
    if (!classicToken.test(token)) throw new BadRequestException('Paste a classic GitHub token with the public_repo scope.');
    const identity = await this.account.identify(token);
    const canSend = identity.scopes.some(scope => sendingScopes.includes(scope));
    if (!canSend) throw new BadRequestException('This token cannot open pull requests. Give it the public_repo scope.');
    const sealedCredentials = this.connections.vault.seal({ token, login: identity.login }, tenant, providerId, 'credentials');
    const configuredAt = new Date();
    await this.connections.storage.db.insert(providerConnections)
      .values({ tenant, providerId, enabled: true, sealedCredentials, configuredAt })
      .onConflictDoUpdate({ target: [providerConnections.tenant, providerConnections.providerId],
        set: { enabled: true, sealedCredentials, configuredAt } });
    return this.view(tenant);
  }

  async disconnect(tenant: string) {
    await this.connections.storage.db.update(providerConnections)
      .set({ enabled: false, sealedCredentials: null, configuredAt: null })
      .where(whereConnection(tenant, providerId));
    return this.view(tenant);
  }
}

@Controller('v1/github-connection')
@UseGuards(TenantGuard)
export class GitHubConnectionController {
  constructor(@Inject(GitHubConnectionService) private readonly github: GitHubConnectionService) {}
  @Get()
  read(@Tenant() tenant: string) { return this.github.view(tenant); }
  @AccountRequired('connect a provider')
  @OwnersOnly(true)
  @DemoUnavailable(demoMessages.accounts)
  @Put()
  connect(@Tenant() tenant: string, @Body(validate(GitHubConnectionDto)) input: GitHubConnectionDto) {
    return this.github.connect(tenant, input.token);
  }
  @AccountRequired('connect a provider')
  @OwnersOnly(true)
  @DemoUnavailable(demoMessages.accounts)
  @Delete()
  disconnect(@Tenant() tenant: string) { return this.github.disconnect(tenant); }
}
