import { createHmac } from 'node:crypto';
import { CanActivate, ExecutionContext, ForbiddenException, Inject, Injectable } from '@nestjs/common';
import { Reflector } from '@nestjs/core';

export const demoRoles = [
  {
    id: 'marketing-lead', tenant: 'demo-marketing-lead', label: 'Marketing lead',
    description: 'Follows how AI answers and search results describe one outdoor gear brand.',
  },
  {
    id: 'agency-strategist', tenant: 'demo-agency-strategist', label: 'Agency strategist',
    description: 'Researches three client sites and shares one combined report.',
  },
  {
    id: 'founder', tenant: 'demo-founder', label: 'Founder',
    description: 'Launches an open-source tool and lists it in directories.',
  },
] as const;
export type DemoRole = typeof demoRoles[number];

export function readDemoConfig(env: NodeJS.ProcessEnv = process.env) {
  if (env.PINLER_DEMO !== 'true') return null;
  const secret = env.PINLER_DEMO_SECRET;
  if (!secret || secret.length < 32) throw new Error('Set PINLER_DEMO_SECRET to a random secret of at least 32 characters.');
  const resetHours = Number(env.PINLER_DEMO_RESET_HOURS ?? '24');
  if (!Number.isInteger(resetHours) || resetHours < 1 || resetHours > 720)
    throw new Error('Set PINLER_DEMO_RESET_HOURS to a whole number of hours from 1 to 720.');
  return { secret, resetHours };
}

// The web server derives the same key from the shared secret, so a role key never reaches a browser.
export function demoAccessKey(secret: string, roleId: string) {
  return createHmac('sha256', secret).update('pinler-demo-role:v1\0' + roleId).digest('base64url');
}

type Operation = { providerId: string; capability: string; input: Record<string, unknown> };
// Imported answers and saved page snapshots are analyzed inside the API: nothing is fetched and nothing is billed.
export function analyzesSavedEvidence({ providerId, capability, input }: Operation) {
  if (providerId === 'answer-evidence') return capability === 'answers';
  const pageSnapshot = typeof input.html === 'string' && input.html.length > 0;
  return providerId === 'page-audit' && capability === 'audit' && pageSnapshot;
}

export const demoMessages = {
  accounts: 'The demo cannot store provider keys or connect accounts. Open your own workspace to connect a provider.',
  github: 'The demo does not use GitHub. Open your own workspace to prepare, send and check submissions.',
  outside: 'The demo does not read outside sites. Open your own workspace to read this page.',
  publishing: 'The demo does not publish anywhere. Open your own workspace to connect your site.',
  tools: 'The demo does not run the free tools. Use them on the Pinler website.',
  writing: 'The demo does not write with AI. Open your own workspace to use a connected writer.',
};

@Injectable()
export class DemoMode {
  private readonly config = readDemoConfig();
  get enabled() { return this.config !== null; }
  get resetHours() { return this.config?.resetHours ?? 0; }
  get tenants(): string[] { return this.enabled ? demoRoles.map(role => role.tenant) : []; }

  credentials() {
    if (!this.config) return [];
    const secret = this.config.secret;
    return demoRoles.map(role => ({ tenant: role.tenant, key: demoAccessKey(secret, role.id) }));
  }

  // Thrown where a demo visitor would reach a paid provider, an outside service or credentials other visitors share.
  refuse(message: string): never {
    throw new ForbiddenException({ code: 'DEMO_UNAVAILABLE', message });
  }
}

export const DemoUnavailable = Reflector.createDecorator<string>();

@Injectable()
export class DemoGuard implements CanActivate {
  constructor(@Inject(DemoMode) private readonly demo: DemoMode, @Inject(Reflector) private readonly reflector: Reflector) {}

  canActivate(context: ExecutionContext) {
    if (!this.demo.enabled) return true;
    const message = this.reflector.getAllAndOverride(DemoUnavailable, [context.getHandler(), context.getClass()]);
    if (message) this.demo.refuse(message);
    return true;
  }
}
