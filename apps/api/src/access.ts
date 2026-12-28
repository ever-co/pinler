import { createHash, timingSafeEqual } from 'node:crypto';
import {
  BadRequestException, CanActivate, createParamDecorator, ExecutionContext, ForbiddenException, Inject, Injectable,
  UnauthorizedException,
} from '@nestjs/common';
import { Reflector } from '@nestjs/core';
import { BrowserAuth } from './browser-auth.js';
import { DemoMode } from './demo.js';
import { IntegrationKeys, type IntegrationKeyScope } from './integration-keys.js';
import type { WorkspaceRole } from './auth-schema.js';
import { isWorkspaceName, workspaceHeader, WorkspaceMembers } from './workspace-members.js';
import type { Request } from 'express';

// The signed-in person behind a browser session, and their role in the workspace the request works in.
export type WorkspacePerson = { userId: string; ownTenant: string; role: WorkspaceRole };
type TenantRequest = Request & { tenant?: string; integrationScope?: IntegrationKeyScope; person?: WorkspacePerson;
  visitor?: boolean };
const digest = (key: string) => createHash('sha256').update(key).digest();
export const IntegrationAccess = Reflector.createDecorator<IntegrationKeyScope>();
// The action a visitor without an account cannot take, written as the end of "Sign up to ...".
export const AccountRequired = Reflector.createDecorator<string>();
// Marks a write a viewer may still make, because it acts on the person and not on the workspace.
export const OpenToViewers = Reflector.createDecorator<true>();
// Marks a write only an owner may make: it holds keys that spend the owner's money or act in their name.
export const OwnersOnly = Reflector.createDecorator<true>();

@Injectable()
export class TenantGuard implements CanActivate {
  private readonly credentials: { tenant: string; hash: Buffer }[];

  constructor(@Inject(BrowserAuth) private readonly browser: BrowserAuth,
    @Inject(IntegrationKeys) private readonly keys: IntegrationKeys, @Inject(Reflector) private readonly reflector: Reflector,
    @Inject(WorkspaceMembers) private readonly members: WorkspaceMembers,
    @Inject(DemoMode) demo: DemoMode = new DemoMode()) {
    const otherSignIn = Boolean(browser.identity) || demo.enabled;
    let config: unknown;
    try { config = JSON.parse(process.env.PINLER_API_KEYS || (otherSignIn ? '{}' : 'null')); } catch { /* validated below */ }
    if (!config || typeof config !== 'object' || Array.isArray(config) || (!otherSignIn && !Object.keys(config).length)) {
      throw new Error('Configure PINLER_API_KEYS with tenant names and distinct bearer credentials.');
    }
    const seen = new Set<string>();
    this.credentials = Object.entries(config).map(([tenant, key]) => {
      if (!/^[a-z0-9][a-z0-9-]{0,79}$/.test(tenant) || typeof key !== 'string'
        || !/^[\x21-\x7e]{32,512}$/.test(key) || seen.has(key)) {
        throw new Error('PINLER_API_KEYS contains an invalid tenant, duplicate credential or invalid token length.');
      }
      seen.add(key);
      return { tenant, hash: digest(key) };
    });
    for (const { tenant, key } of demo.credentials()) {
      if (seen.has(key)) throw new Error('PINLER_API_KEYS reuses a demo role key.');
      this.credentials.push({ tenant, hash: digest(key) });
    }
  }

  async canActivate(context: ExecutionContext): Promise<boolean> {
    const request = context.switchToHttp().getRequest<TenantRequest>();
    const match = /^Bearer ([\x21-\x7e]{32,512})$/i.exec(request.headers.authorization || '');
    if (match) {
      const key = await this.keys.lookup(match[1]!);
      if (key) {
        // A stored account key takes precedence over the same value in operator configuration.
        if (!key.active) throw new UnauthorizedException('A valid project tenant credential is required.');
        const scope = this.reflector.get(IntegrationAccess, context.getHandler());
        if (!scope || (scope === 'research' && key.scope !== 'research'))
          throw new ForbiddenException('This integration key does not have access to this operation.');
        request.tenant = key.tenant;
        request.integrationScope = key.scope;
        return true;
      }
      const hash = digest(match[1]!);
      for (const entry of this.credentials) {
        if (timingSafeEqual(entry.hash, hash)) {
          request.tenant = entry.tenant;
          return true;
        }
      }
    }
    const session = /^PinlerSession ([^\s]{32,512})$/.exec(request.headers.authorization ?? '');
    if (session) {
      const member = await this.browser.member(session[1]!);
      if (member) {
        const action = 'anonymous' in member && this.reflector.getAllAndOverride(AccountRequired, [context.getHandler(), context.getClass()]);
        if (action) throw new ForbiddenException({ code: 'ACCOUNT_REQUIRED', message: 'Sign up to ' + action + '.' });
        const chosen = await this.chosenWorkspace(request, member);
        const openToViewers = this.reflector.get(OpenToViewers, context.getHandler()) === true;
        const reads = request.method === 'GET' || request.method === 'HEAD';
        const viewer = chosen.role === 'viewer';
        if (viewer && !reads && !openToViewers) throw new ForbiddenException('Viewers can read this workspace but not change it.');
        const ownersOnly = this.reflector.get(OwnersOnly, context.getHandler()) === true;
        const owner = chosen.role === 'owner';
        if (ownersOnly && !owner) throw new ForbiddenException('Only an owner of this workspace can change its connections and keys.');
        request.tenant = chosen.tenant;
        request.person = { userId: member.userId, ownTenant: member.tenant, role: chosen.role };
        request.visitor = 'anonymous' in member;
        return true;
      }
    }
    throw new UnauthorizedException('A valid project tenant credential is required.');
  }

  // A person works in their own workspace unless they name one they joined.
  private async chosenWorkspace(request: TenantRequest, member: { userId: string; tenant: string }) {
    const asked = request.headers[workspaceHeader];
    if (asked === undefined || asked === member.tenant) return { tenant: member.tenant, role: 'owner' as const };
    const named = typeof asked === 'string' && isWorkspaceName(asked);
    if (!named) throw new BadRequestException('The workspace header must name one workspace.');
    const role = await this.members.role(member.userId, asked);
    if (!role) throw new ForbiddenException('You are not a member of this workspace.');
    return { tenant: asked, role };
  }
}

export const Tenant = createParamDecorator((_value: unknown, context: ExecutionContext) =>
  context.switchToHttp().getRequest<TenantRequest>().tenant);

export const CallerIntegrationScope = createParamDecorator((_value: unknown, context: ExecutionContext) =>
  context.switchToHttp().getRequest<TenantRequest>().integrationScope);

export const Person = createParamDecorator((_value: unknown, context: ExecutionContext) =>
  context.switchToHttp().getRequest<TenantRequest>().person);
