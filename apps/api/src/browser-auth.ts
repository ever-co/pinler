import { createHash, randomUUID } from 'node:crypto';
import { BadRequestException, ConflictException, ForbiddenException, Inject, Injectable, NotFoundException, ServiceUnavailableException, UnauthorizedException } from '@nestjs/common';
import { and, eq } from 'drizzle-orm';
import { betterAuth } from 'better-auth';
import { drizzleAdapter } from 'better-auth/adapters/drizzle';
import { genericOAuth, type GenericOAuthConfig } from 'better-auth/plugins/generic-oauth';
import { magicLink } from 'better-auth/plugins/magic-link';
import { anonymous } from 'better-auth/plugins/anonymous';
import { createAuthMiddleware } from 'better-auth/api';
import nodemailer from 'nodemailer';
import { ResearchDatabase } from './database.js';
import { personalTenant } from './account-tenant.js';
import { claimWorkspace } from './anonymous-workspaces.js';
import { authUser, authAccount, authSession, authVerification, authRateLimit } from './auth-schema.js';

const socialIds = ['google', 'github', 'facebook', 'linkedin'] as const;
type SocialId = typeof socialIds[number];
const freshnessSeconds = 15 * 60;
const accountFields = { id: authAccount.id, providerId: authAccount.providerId };
type AccountRecord = { id: string; providerId: string };
const schema = { user: authUser, account: authAccount, session: authSession, verification: authVerification, rateLimit: authRateLimit };

function origin(value: string) {
  const url = new URL(value);
  const local = ['localhost', '127.0.0.1', '[::1]'].includes(url.hostname);
  if (url.username || url.password || url.pathname !== '/' || url.search || url.hash ||
    (url.protocol !== 'https:' && !(local && url.protocol === 'http:' && process.env.NODE_ENV !== 'production'))) {
    throw new Error('Identity URLs require an HTTPS origin or a local development origin.');
  }
  return url.origin;
}

function loadConfig() {
  const env = process.env;
  const publicUrl = env.PINLER_AUTH_URL && origin(env.PINLER_AUTH_URL);
  const issuer = env.PINLER_EVER_ID_ISSUER && origin(env.PINLER_EVER_ID_ISSUER);
  const everId = Boolean(issuer && env.PINLER_EVER_ID_CLIENT_ID && env.PINLER_EVER_ID_CLIENT_SECRET);
  const mail = Boolean(env.PINLER_AUTH_SMTP_URL && env.PINLER_AUTH_EMAIL_FROM);
  const emailPassword = mail && env.PINLER_AUTH_EMAIL_PASSWORD !== 'false';
  const magic = mail && env.PINLER_AUTH_MAGIC_LINK !== 'false';
  const social: SocialId[] = [];
  const socialProviders: Partial<Record<SocialId, { clientId: string; clientSecret: string; requireEmailVerification: true }>> = {};
  for (const provider of socialIds) {
    const prefix = 'PINLER_AUTH_' + provider.toUpperCase();
    const clientId = env[prefix + '_CLIENT_ID'];
    const clientSecret = env[prefix + '_CLIENT_SECRET'];
    if (clientId && clientSecret) {
      social.push(provider);
      socialProviders[provider] = { clientId, clientSecret, requireEmailVerification: true };
    }
  }
  const methods = { everId, emailPassword, magicLink: magic, social };
  const enabled = Boolean(everId || emailPassword || magic || social.length);
  if (enabled && (!publicUrl || !env.PINLER_AUTH_SECRET || env.PINLER_AUTH_SECRET.length < 32)) {
    throw new Error('Set the public Pinler auth origin and a dedicated signing secret of at least 32 characters.');
  }
  const bindings = new Map<string, string>();
  if (env.PINLER_AUTH_WORKSPACE_BINDINGS) {
    const entries: unknown = JSON.parse(env.PINLER_AUTH_WORKSPACE_BINDINGS);
    if (!entries || typeof entries !== 'object' || Array.isArray(entries)) throw new Error('Invalid browser workspace bindings.');
    for (const [user, tenant] of Object.entries(entries)) {
      if (!/^[a-zA-Z0-9-]{16,64}$/.test(user) || typeof tenant !== 'string' || !/^[a-z0-9][a-z0-9-]{0,79}$/.test(tenant))
        throw new Error('Invalid browser workspace binding.');
      bindings.set(user, tenant);
    }
  }
  return { publicUrl, issuer, methods, enabled, socialProviders, bindings };
}

function isVisitor(user: object) {
  return 'isAnonymous' in user && user.isAnonymous === true;
}

// A visitor who started without an account keeps their work when they sign in or sign up in the same browser.
// The plugin's own hand-over reads the session after every sign-in and expires the cookie of a revoked session,
// which also drops the session the sign-in just created. This one only looks the visitor's session up.
function visitorAccounts(storage: ResearchDatabase, tenantFor: (userId: string) => string) {
  const plugin = anonymous({ emailDomainName: 'visitors.pinler.invalid', generateName: () => 'Visitor' });
  const [signIn] = plugin.hooks.after;
  const handOver = createAuthMiddleware(async ctx => {
    const created = ctx.context.newSession;
    if (!created || isVisitor(created.user)) return;
    const token = await ctx.getSignedCookie(ctx.context.authCookies.sessionToken.name, ctx.context.secret);
    if (!token) return;
    const previous = await ctx.context.internalAdapter.findSession(token);
    if (!previous || !isVisitor(previous.user)) return;
    const sameUser = previous.user.id === created.user.id;
    const expired = previous.session.expiresAt < new Date();
    if (sameUser || expired) return;
    await claimWorkspace(storage.db, personalTenant(previous.user.id), tenantFor(created.user.id));
    await ctx.context.internalAdapter.deleteUser(previous.user.id);
  });
  return { ...plugin, hooks: { ...plugin.hooks, after: [{ matcher: signIn.matcher, handler: handOver }] } };
}

function createIdentity(storage: ResearchDatabase, config: ReturnType<typeof loadConfig>, tenantFor: (userId: string) => string) {
  const { publicUrl, methods, issuer } = config;
  const mailer = methods.emailPassword || methods.magicLink ? nodemailer.createTransport(process.env.PINLER_AUTH_SMTP_URL!, {
    disableFileAccess: true, disableUrlAccess: true,
  }) : undefined;
  async function send(email: string, url: string, subject: string, instruction: string) {
    if (!mailer || new URL(url).origin !== publicUrl) throw new Error('Sign-in mail is unavailable.');
    await mailer.sendMail({ from: process.env.PINLER_AUTH_EMAIL_FROM, to: { name: '', address: email },
      subject, text: instruction + '\n\n' + url });
  }
  const { google, ...socialProviders } = config.socialProviders;
  const oidc: GenericOAuthConfig[] = [];
  if (google) {
    oidc.push({
      providerId: 'google', name: 'Google', clientId: google.clientId, clientSecret: google.clientSecret,
      discoveryUrl: 'https://accounts.google.com/.well-known/openid-configuration',
      scopes: ['openid', 'profile', 'email'], pkce: true, requireIdTokenVerification: true,
      accountSubject: ({ profile, tokens }) => {
        if (!tokens.idToken || typeof profile.sub !== 'string' || !profile.sub)
          throw new Error('Google did not return a verified subject.');
        return profile.sub;
      },
    });
  }
  if (methods.everId) {
    oidc.push({
      providerId: 'ever-id', name: 'Ever ID', discoveryUrl: issuer + '/.well-known/openid-configuration',
      clientId: process.env.PINLER_EVER_ID_CLIENT_ID!, clientSecret: process.env.PINLER_EVER_ID_CLIENT_SECRET!,
      tokenEndpointAuth: { method: 'client_secret_basic' }, pkce: true, requireIdTokenVerification: true,
      scopes: ['openid', 'profile', 'email'], postLogoutRedirectURI: publicUrl + '/',
      accountSubject: ({ profile, tokens }) => {
        // The provider verifies the signature, audience and request nonce before resolving the account.
        const encoded = tokens.idToken?.split('.')[1];
        if (!encoded) throw new Error('Ever ID did not return an identity token.');
        const claims = JSON.parse(Buffer.from(encoded, 'base64url').toString('utf8'));
        if (claims.iss !== issuer || typeof claims.sub !== 'string' || !claims.sub || claims.sub !== profile.sub)
          throw new Error('The Ever ID identity does not match the configured issuer.');
        return createHash('sha256').update(JSON.stringify([issuer, claims.sub])).digest('hex');
      },
    });
  }
  return betterAuth({
    appName: 'Ever Pinler', baseURL: publicUrl, basePath: '/api/auth', secret: process.env.PINLER_AUTH_SECRET,
    database: drizzleAdapter(storage.db, { provider: 'pg', schema, transaction: true }),
    trustedOrigins: [publicUrl!], telemetry: { enabled: false }, logger: { disabled: true },
    user: { validateUserInfo: ({ user, source }) => {
      if (!source.oauth || user.emailVerified === true) return;
      // This provider returns a subject and email without a verification claim. Only an explicitly
      // connected subject may be used again after the local owner has proven the email and signed in.
      if (source.oauth.providerId === 'facebook' && (source.action === 'link-account' || source.action === 'sign-in')) return;
      return { error: 'email_not_verified', errorDescription: 'Verify your email address with your identity provider.' };
    } },
    account: { accountLinking: { enabled: true, disableImplicitLinking: true, allowDifferentEmails: false,
      requireLocalEmailVerified: true, trustedProviders: ['facebook'] }, encryptOAuthTokens: true, storeStateStrategy: 'database' },
    session: { expiresIn: 8 * 60 * 60, freshAge: freshnessSeconds, disableSessionRefresh: true, cookieCache: { enabled: false } },
    advanced: { cookiePrefix: 'pinler-id', useSecureCookies: publicUrl!.startsWith('https:'),
      database: { generateId: () => randomUUID() }, ipAddress: { ipAddressHeaders: ['x-pinler-client-ip'] } },
    rateLimit: { enabled: true, storage: 'database' },
    emailAndPassword: { enabled: methods.emailPassword, requireEmailVerification: true, minPasswordLength: 12,
      revokeSessionsOnPasswordReset: true,
      sendResetPassword: ({ user, url }) => send(user.email, url, 'Reset your Pinler password', 'Choose a new password for your research workspace.') },
    emailVerification: { sendOnSignUp: true, sendOnSignIn: true, autoSignInAfterVerification: true,
      sendVerificationEmail: ({ user, url }) => send(user.email, url, 'Verify your Pinler email address', 'Confirm this email address to open your research workspace.') },
    socialProviders,
    plugins: [
      visitorAccounts(storage, tenantFor),
      ...(methods.magicLink ? [magicLink({ storeToken: 'hashed', expiresIn: 600,
        sendMagicLink: ({ email, url }) => send(email, url, 'Sign in to Pinler', 'Open this single-use link to sign in. It expires in ten minutes.') })] : []),
      ...(oidc.length ? [genericOAuth({ config: oidc })] : []),
    ],
  });
}

@Injectable()
export class BrowserAuth {
  private readonly config = loadConfig();
  readonly methods = this.config.methods;
  readonly identity: ReturnType<typeof createIdentity> | undefined;

  constructor(@Inject(ResearchDatabase) private readonly storage: ResearchDatabase) {
    if (this.config.enabled) this.identity = createIdentity(storage, this.config, userId => this.tenantFor(userId));
  }
  get publicUrl() { return this.config.publicUrl; }

  async verifiedAccount(headers: Headers, requireFresh: boolean) {
    const active = await this.identity?.api.getSession({ headers });
    if (!active?.user.emailVerified) throw new UnauthorizedException('Sign in with your verified account.');
    if (requireFresh && Date.now() - active.session.createdAt.getTime() >= freshnessSeconds * 1000)
      throw new ForbiddenException({ code: 'SESSION_NOT_FRESH', message: 'Sign in again to change your account settings.' });
    return active.user.id;
  }

  private describeAccounts(rows: AccountRecord[]) {
    const enabled = new Set<string>(this.methods.social);
    if (this.methods.everId) enabled.add('ever-id');
    if (this.methods.emailPassword) enabled.add('credential');
    const available = rows.filter(row => enabled.has(row.providerId)).length;
    return rows.map(row => ({ ...row, canDisconnect: row.providerId !== 'credential' &&
      (this.methods.magicLink || available > Number(enabled.has(row.providerId))) }));
  }

  async listAccounts(userId: string) {
    const rows = await this.storage.db.select(accountFields).from(authAccount)
      .where(eq(authAccount.userId, userId)).orderBy(authAccount.providerId, authAccount.id);
    return this.describeAccounts(rows);
  }

  async unlinkAccount(userId: string, accountId: unknown) {
    if (typeof accountId !== 'string' || !accountId || accountId.length > 128)
      throw new BadRequestException('Supply a sign-in method identifier.');
    return this.storage.db.transaction(async tx => {
      // Serialize removals per owner so concurrent requests cannot each count the other method.
      const [owner] = await tx.select({ verified: authUser.emailVerified }).from(authUser)
        .where(eq(authUser.id, userId)).for('update');
      if (!owner?.verified) throw new UnauthorizedException('Sign in with your verified account.');
      const rows = await tx.select(accountFields).from(authAccount).where(eq(authAccount.userId, userId));
      const selected = this.describeAccounts(rows).find(row => row.id === accountId);
      if (!selected) throw new NotFoundException('This sign-in method was not found.');
      if (selected.providerId === 'credential') throw new BadRequestException('Use password recovery to manage your password.');
      if (!selected.canDisconnect) throw new ConflictException({ code: 'LAST_SIGN_IN_METHOD', message: 'Keep one available sign-in method.' });
      await tx.delete(authAccount).where(and(eq(authAccount.userId, userId), eq(authAccount.id, accountId)));
      return { status: true };
    });
  }

  async member(sessionCookie: string) {
    if (!this.identity || !/^[A-Za-z0-9%+/_=.~-]{32,512}$/.test(sessionCookie)) return null;
    const name = (this.publicUrl!.startsWith('https:') ? '__Secure-' : '') + 'pinler-id.session_token';
    const active = await this.identity.api.getSession({ headers: { cookie: name + '=' + sessionCookie } }).catch(() => {
      throw new ServiceUnavailableException('The sign-in service is unavailable.');
    });
    if (!active) return null;
    const member = { userId: active.user.id, tenant: this.tenantFor(active.user.id) };
    if (active.user.emailVerified) return member;
    if (active.user.isAnonymous !== true) return null;
    return { ...member, anonymous: true as const, expiresAt: active.session.expiresAt.toISOString() };
  }

  tenantFor(userId: string) { return this.config.bindings.get(userId) ?? personalTenant(userId); }
}
