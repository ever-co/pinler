import type { Express } from 'express';
import { createRemoteJWKSet, jwtVerify, type RemoteJWKSetOptions } from 'jose';
import { z } from 'zod';

const scope = 'pinler:research';
const httpsUrl = z.url().refine((s) => new URL(s).protocol === 'https:', 'HTTPS is required.');
const settings = z.object({
  issuer: httpsUrl,
  resource: httpsUrl,
  jwks: httpsUrl,
  subjects: z.record(z.string(), z.string().min(32).max(512)),
});
export function oidc(app: Express, keyOptions?: RemoteJWKSetOptions) {
  if (!process.env.PINLER_MCP_OIDC_ISSUER) return undefined;
  const cfg = settings.parse({
    issuer: process.env.PINLER_MCP_OIDC_ISSUER,
    resource: process.env.PINLER_MCP_PUBLIC_URL,
    jwks: process.env.PINLER_MCP_JWKS_URL,
    subjects: JSON.parse(process.env.PINLER_MCP_OIDC_BINDINGS || '{}'),
  });
  const resource = new URL(cfg.resource);
  if (
    resource.pathname !== '/mcp' ||
    resource.search ||
    resource.hash ||
    resource.username ||
    resource.password
  )
    throw new Error('PINLER_MCP_PUBLIC_URL must be the absolute HTTPS /mcp resource.');
  const path = '/.well-known/oauth-protected-resource' + resource.pathname;
  const metadata = {
    resource: resource.href,
    resource_name: 'Ever Pinler research',
    authorization_servers: [cfg.issuer],
    scopes_supported: [scope],
    bearer_methods_supported: ['header'],
  };
  app.get([path, '/.well-known/oauth-protected-resource'], (_req, res) => res.json(metadata));
  const keys = createRemoteJWKSet(new URL(cfg.jwks), keyOptions);
  return {
    challenge: 'Bearer resource_metadata="' + new URL(path, resource).href + '", scope="' + scope + '"',
    async resolve(token: string) {
      const { payload } = await jwtVerify(token, keys, {
        issuer: cfg.issuer,
        audience: cfg.resource,
        algorithms: ['RS256', 'PS256', 'ES256', 'EdDSA'],
        requiredClaims: ['sub', 'exp', 'iat'],
      });
      if (
        !payload.sub ||
        typeof payload.scope !== 'string' ||
        !payload.scope.split(' ').includes(scope) ||
        !Object.hasOwn(cfg.subjects, payload.sub)
      )
        throw new Error('Unbound research identity.');
      return 'Bearer ' + cfg.subjects[payload.sub];
    },
  };
}
