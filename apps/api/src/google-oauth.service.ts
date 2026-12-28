import { createHash, randomBytes } from 'node:crypto';
import { BadGatewayException, BadRequestException, ConflictException, Inject, Injectable, ServiceUnavailableException } from '@nestjs/common';
import { ConnectionsService, googleProvider } from './connections.service.js';
import type { OAuthCompleteDto } from './dto.js';

type Row = Record<string, unknown>;
const text = (input: unknown) => typeof input === 'string' ? input : undefined;
const records = (x: unknown): Row[] => Array.isArray(x) ? x.filter(v => v && typeof v === 'object') : [];
const digest = (x: string) => createHash('sha256').update(x).digest('base64url');
const scope = (id: string) => 'https://www.googleapis.com/auth/' + (id === 'google-analytics' ? 'analytics.readonly' : 'webmasters.readonly');

@Injectable()
export class GoogleOAuthService {
  constructor(@Inject(ConnectionsService) private readonly connections: ConnectionsService) {}
  private assertProvider(id: string) {
    if (!googleProvider(id)) throw new BadRequestException('This provider does not support Google authorization.');
  }
  private config() {
    const clientId = process.env.PINLER_GOOGLE_OAUTH_CLIENT_ID;
    const clientSecret = process.env.PINLER_GOOGLE_OAUTH_CLIENT_SECRET;
    const redirectUri = process.env.PINLER_GOOGLE_REDIRECT_URI;
    let redirect: URL;
    try { redirect = new URL(redirectUri || ''); }
    catch { throw new ServiceUnavailableException('Google authorization requires a registered application redirect URI.'); }
    if (!clientId || !clientSecret || !redirectUri || redirect.username || redirect.password || redirect.hash ||
      !(redirect.protocol === 'https:' || (redirect.protocol === 'http:' && ['localhost','127.0.0.1','[::1]'].includes(redirect.hostname)))) {
      throw new ServiceUnavailableException('Configure the Google authorization client and registered application redirect URI.');
    }
    return { clientId, clientSecret, redirectUri };
  }
  private async json(url: URL | string, init: RequestInit): Promise<Row> {
    let response: Response;
    try { response = await fetch(url, { ...init, redirect: 'error', signal: AbortSignal.timeout(12000) }); }
    catch { throw new BadGatewayException('The Google authorization service could not be reached.'); }
    if (!response.ok) {
      if (String(url) === 'https://oauth2.googleapis.com/token' && response.status === 400 &&
          init.body instanceof URLSearchParams && init.body.get('grant_type') === 'refresh_token') {
        const error = await response.json().catch(() => null);
        if (error?.error === 'invalid_grant')
          throw new ConflictException('Google authorization expired or was revoked. Reconnect this provider.');
      }
      if (response.status === 401)
        throw new ConflictException('Google rejected the access token. Reconnect this provider.');
      throw new BadGatewayException('Google rejected this operation. Check the grant and enabled reporting APIs.');
    }
    try { return await response.json() as Row; }
    catch { throw new BadGatewayException('Google returned an unreadable response.'); }
  }

  async start(tenant: string, id: string) {
    this.assertProvider(id);
    const { clientId, redirectUri } = this.config();
    const verifier = randomBytes(32).toString('base64url');
    const state = id + '.' + randomBytes(32).toString('base64url');
    const expiresAt = await this.connections.reserveState(tenant, id, digest(state), verifier, redirectUri, clientId);
    const url = new URL('https://accounts.google.com/o/oauth2/v2/auth');
    url.search = new URLSearchParams({ client_id: clientId, redirect_uri: redirectUri, response_type: 'code',
      scope: scope(id), state, code_challenge_method: 'S256', code_challenge: digest(verifier),
      access_type: 'offline', prompt: 'consent' }).toString();
    return { authorizationUrl: url.toString(), expiresAt };
  }

  async complete(tenant: string, id: string, input: OAuthCompleteDto) {
    this.assertProvider(id);
    const { clientId, clientSecret, redirectUri } = this.config();
    const hashed = digest(input.state);
    const proof = await this.connections.consumeState(tenant, id, hashed);
    if (proof.clientId !== clientId || proof.redirectUri !== redirectUri) throw new BadRequestException('The OAuth client changed. Start again.');
    const grant = await this.json('https://oauth2.googleapis.com/token', { method: 'POST', body: new URLSearchParams({
      grant_type: 'authorization_code', client_id: clientId, client_secret: clientSecret, redirect_uri: redirectUri,
      code_verifier: proof.verifier!, code: input.code,
    }) });
    const refreshToken = text(grant.refresh_token);
    if (!refreshToken || (typeof grant.scope === 'string' && !grant.scope.split(' ').includes(scope(id)))) {
      throw new BadGatewayException('Google did not grant persistent read access. Reconnect and approve the requested scope.');
    }
    // Select a new property after every new grant. Property IDs from an earlier account never carry forward.
    return this.connections.finishState(tenant, id, hashed, { refreshToken, clientId, clientSecret });
  }

  async properties(tenant: string, id: string) {
    this.assertProvider(id);
    const c = await this.connections.propertyCredentials(tenant, id);
    let token: string | undefined = c.accessToken;
    if (c.refreshToken && c.clientId && c.clientSecret) {
      const grant = await this.json('https://oauth2.googleapis.com/token', { method: 'POST', body: new URLSearchParams({
        grant_type: 'refresh_token', refresh_token: c.refreshToken, client_id: c.clientId, client_secret: c.clientSecret,
      }) });
      token = text(grant.access_token);
    }
    if (!token) throw new ServiceUnavailableException('Connect a Google account before selecting its reporting property.');
    const headers = { authorization: 'Bearer ' + token };
    if (id === 'search-console') {
      const result = await this.json('https://www.googleapis.com/webmasters/v3/sites', { headers });
      const readable = new Set(['siteOwner', 'siteFullUser', 'siteRestrictedUser']);
      return records(result.siteEntry).filter(site => readable.has(String(site.permissionLevel)) && text(site.siteUrl))
        .map(site => ({ id: String(site.siteUrl), label: String(site.siteUrl) }));
    }
    const properties = new Map<string, { id: string; label: string }>();
    const tokens = new Set<string>();
    let next = '';
    do {
      const url = new URL('https://analyticsadmin.googleapis.com/v1beta/accountSummaries');
      url.searchParams.set('pageSize', '200');
      if (next) url.searchParams.set('pageToken', next);
      const result = await this.json(url, { headers });
      for (const account of records(result.accountSummaries)) {
        for (const p of records(account.propertySummaries)) {
          const match = /^properties\/(\d+)$/.exec(String(p.property));
          if (match) properties.set(match[1]!, { id: match[1]!, label: text(p.displayName) || match[1]! });
        }
      }
      next = text(result.nextPageToken) || '';
      if (next && (tokens.has(next) || tokens.size >= 100)) throw new BadGatewayException('The property inventory exceeded the discovery limit.');
      tokens.add(next);
    } while (next);
    return [...properties.values()];
  }
}
