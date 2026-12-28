import { createHash, timingSafeEqual } from 'node:crypto';
import { isIP } from 'node:net';
import { Controller, Get, Header, Inject, Post, Req, Res, ServiceUnavailableException } from '@nestjs/common';
import type { Request, Response } from 'express';
import { BrowserAuth } from './browser-auth.js';
import { IntegrationKeys } from './integration-keys.js';
import { AnonymousWorkspaces } from './anonymous-workspaces.js';

const postFields: Record<string, string[]> = {
  'create-integration-key': ['name', 'scope', 'expiresInDays'],
  'revoke-integration-key': ['id'],
  'sign-in/social': ['provider', 'callbackURL', 'errorCallbackURL', 'disableRedirect', 'additionalParams'],
  'link-social': ['provider', 'callbackURL', 'errorCallbackURL', 'disableRedirect'],
  'unlink-account': ['accountId'],
  'sign-in/email': ['email', 'password', 'callbackURL', 'rememberMe'],
  'sign-up/email': ['name', 'email', 'password', 'callbackURL'],
  'sign-in/magic-link': ['email', 'callbackURL'],
  'request-password-reset': ['email', 'redirectTo'],
  'reset-password': ['token', 'newPassword'],
  'sign-out': ['callbackURL', 'disableRedirect'],
};
const getPath = /^(?:callback\/(?:ever-id|google|github|facebook|linkedin)|verify-email|magic-link\/verify|reset-password\/[a-zA-Z0-9_-]{1,256})$/;
const digest = (s: string) => createHash('sha256').update(s).digest();
// Ever ID opens its own registration form for prompt=create. Nothing else reaches the authorization URL.
function registrationRequest(body: Record<string, unknown>) {
  if (!Object.hasOwn(body, 'additionalParams')) return true;
  const params = body.additionalParams as Record<string, unknown> | null;
  const isObject = typeof params === 'object' && params !== null && !Array.isArray(params);
  const onlyPrompt = isObject && Object.keys(params).length === 1 && params.prompt === 'create';
  return body.provider === 'ever-id' && onlyPrompt;
}
function localDestination(value: unknown, publicUrl: string) {
  if (typeof value !== 'string' || !value || value.length > 2048 || /[\\\u0000-\u001f\u007f]/.test(value)) return false;
  try {
    const target = new URL(value, publicUrl);
    return target.origin === publicUrl && !target.username && !target.password;
  } catch { return false; }
}
function clientAddress(req: Request) {
  const secret = process.env.PINLER_AUTH_RELAY_SECRET;
  const claimedIp = req.get('x-pinler-client-ip') ?? '';
  const supplied = req.get('x-pinler-auth-relay') ?? '';
  if (secret && secret.length >= 32 && supplied && isIP(claimedIp) && timingSafeEqual(digest(secret), digest(supplied))) return claimedIp;
  return req.socket.remoteAddress || '127.0.0.1';
}
function identityHeaders(req: Request) {
  const headers = new Headers({ 'x-pinler-client-ip': clientAddress(req) });
  for (const key of ['cookie', 'origin', 'content-type', 'user-agent']) {
    const value = req.get(key);
    if (value) headers.set(key, value);
  }
  return headers;
}
// The browser keeps the visitor's cookie as long as their workspace lasts, not the eight hours of a signed-in session.
function lastingCookie(cookie: string, seconds: number) {
  return cookie.replace(/;\s*Max-Age=\d+/i, '; Max-Age=' + seconds).replace(/;\s*Expires=[^;]*/i, '');
}

@Controller()
export class BrowserAuthController {
  constructor(@Inject(BrowserAuth) private readonly browser: BrowserAuth,
    @Inject(IntegrationKeys) private readonly keys: IntegrationKeys,
    @Inject(AnonymousWorkspaces) private readonly visitors: AnonymousWorkspaces) {}

  @Get('v1/auth/methods') @Header('Cache-Control', 'no-store')
  methods() { return this.browser.methods; }

  @Get('api/auth/anonymous') @Header('Cache-Control', 'no-store')
  challenge(@Res() res: Response) {
    if (!this.browser.identity || !this.visitors.enabled)
      return res.status(404).json({ message: 'Starting without an account is unavailable. Sign in or create an account.' });
    return res.json(this.visitors.challenge());
  }

  @Post('api/auth/anonymous')
  async start(@Req() req: Request, @Res() res: Response) {
    res.set({ 'Cache-Control': 'no-store', 'Referrer-Policy': 'no-referrer' });
    const { identity, publicUrl } = this.browser;
    if (!identity || !publicUrl || !this.visitors.enabled)
      return res.status(404).json({ message: 'Starting without an account is unavailable. Sign in or create an account.' });
    if (req.get('origin') !== publicUrl) return res.status(403).json({ message: 'Invalid sign-in origin.' });
    const body: unknown = req.body;
    const validBody = req.is('application/json') && typeof body === 'object' && body !== null && !Array.isArray(body) &&
      Object.keys(body).every(key => key === 'challenge' || key === 'proof');
    if (!validBody) return res.status(400).json({ message: 'Invalid start request.' });
    const headers = identityHeaders(req);
    const current = await identity.api.getSession({ headers }).catch(() => null);
    if (current?.user.emailVerified || current?.user.isAnonymous) return res.json({ status: 'existing' });
    const { challenge, proof } = body as Record<string, unknown>;
    const reservation = await this.visitors.reserve(challenge, proof, clientAddress(req));
    let userId: string | undefined;
    try {
      const created = await identity.api.signInAnonymous({ headers, returnHeaders: true });
      userId = created.response.user.id;
      await this.visitors.activate(reservation, userId, created.response.token);
      const seconds = Math.floor((reservation.expiresAt.getTime() - Date.now()) / 1000);
      for (const cookie of created.headers.getSetCookie()) res.append('Set-Cookie', lastingCookie(cookie, seconds));
      return res.status(201).json({ status: 'created', expiresAt: reservation.expiresAt.toISOString() });
    } catch {
      if (userId) await this.visitors.discard(userId);
      await this.visitors.release(reservation);
      throw new ServiceUnavailableException('Your workspace could not be opened. Try again in a moment.');
    }
  }

  @Get('v1/auth/session') @Header('Cache-Control', 'no-store')
  async session(@Req() req: Request, @Res() res: Response) {
    const match = /^PinlerSession ([^\s]{32,512})$/.exec(req.get('authorization') || '');
    const member = match && await this.browser.member(match[1]!);
    return member ? res.json(member) : res.status(401).json({ message: 'Sign in to your workspace.' });
  }

  @Get(['api/auth/callback/:provider', 'api/auth/verify-email', 'api/auth/magic-link/verify', 'api/auth/reset-password/:token', 'api/auth/error', 'api/auth/list-accounts', 'api/auth/integration-keys'])
  read(@Req() req: Request, @Res() res: Response) { return this.handle(req, res); }

  @Post(Object.keys(postFields).map(path => 'api/auth/' + path))
  write(@Req() req: Request, @Res() res: Response) { return this.handle(req, res); }

  private async handle(req: Request, res: Response) {
    res.set({ 'Cache-Control': 'no-store', 'Referrer-Policy': 'no-referrer' });
    const { identity, publicUrl } = this.browser;
    if (!identity || !publicUrl) return res.status(404).json({ message: 'Account sign-in is unavailable.' });
    const url = new URL(req.originalUrl, publicUrl);
    const path = url.pathname.slice('/api/auth/'.length);
    if (req.method === 'GET' && path === 'error') return res.redirect(303, publicUrl + '/?authError=1');
    if (req.method === 'POST') {
      if (!Object.hasOwn(postFields, path)) return res.sendStatus(404);
      if (req.get('origin') !== publicUrl) return res.status(403).json({ message: 'Invalid sign-in origin.' });
      if (!req.is('application/json') || !req.body || typeof req.body !== 'object' || Array.isArray(req.body) ||
        Object.keys(req.body).some(k => !postFields[path]!.includes(k)) || Buffer.byteLength(JSON.stringify(req.body)) > 16_384)
        return res.status(400).json({ message: 'Invalid sign-in request.' });
      if (!registrationRequest(req.body)) return res.status(400).json({ message: 'Invalid sign-in request.' });
      for (const field of ['callbackURL', 'errorCallbackURL', 'redirectTo']) {
        if (Object.hasOwn(req.body, field) && !localDestination(req.body[field], publicUrl))
          return res.status(400).json({ message: 'Use a destination on this workspace.' });
      }
    } else if (req.method !== 'GET' || (path !== 'integration-keys' && path !== 'list-accounts' && !getPath.test(path))) return res.sendStatus(404);
    const headers = identityHeaders(req);
    if (path === 'integration-keys' || path === 'create-integration-key' || path === 'revoke-integration-key') {
      const userId = await this.browser.verifiedAccount(headers, path !== 'integration-keys');
      if (path === 'integration-keys') return res.json(await this.keys.list(userId));
      if (path === 'create-integration-key') return res.status(201).json(await this.keys.create(userId, req.body));
      return res.status(200).json(await this.keys.revoke(userId, req.body.id));
    }
    if (path === 'list-accounts' || path === 'link-social' || path === 'unlink-account') {
      const userId = await this.browser.verifiedAccount(headers, path !== 'list-accounts');
      if (path === 'list-accounts') return res.json(await this.browser.listAccounts(userId));
      if (path === 'unlink-account') return res.status(200).json(await this.browser.unlinkAccount(userId, req.body.accountId));
    }
    const result = await identity.handler(new globalThis.Request(url, { method: req.method, headers,
      body: req.method === 'POST' ? JSON.stringify(req.body) : undefined })).catch(() => {
        throw new ServiceUnavailableException('The sign-in service is unavailable.');
      });
    for (const key of ['content-type', 'location', 'retry-after']) {
      const value = result.headers.get(key);
      if (value) res.set(key, value);
    }
    if (result.status === 429 && !result.headers.has('retry-after')) {
      const seconds = result.headers.get('x-retry-after');
      if (seconds && /^\d{1,8}$/.test(seconds)) res.set('Retry-After', seconds);
    }
    for (const cookie of result.headers.getSetCookie()) res.append('Set-Cookie', cookie);
    return res.status(result.status).send(Buffer.from(await result.arrayBuffer()));
  }
}
