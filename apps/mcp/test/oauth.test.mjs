import { test } from 'node:test';
import assert from 'node:assert/strict';
import { randomBytes } from 'node:crypto';
import express from 'express';
import { generateKeyPair, exportJWK, SignJWT, customFetch } from 'jose';
import { oidc } from '../dist/oauth.js';

test('OAuth gateway binds the verified audience, scope and subject to one workspace', async () => {
  const { privateKey, publicKey } = await generateKeyPair('ES256');
  const tenantKey = randomBytes(32).toString('base64url');
  const issuer = 'https://identity.example.org',
    resource = 'https://research.example.org/mcp';
  Object.assign(process.env, {
    PINLER_MCP_OIDC_ISSUER: issuer,
    PINLER_MCP_PUBLIC_URL: resource,
    PINLER_MCP_JWKS_URL: issuer + '/keys',
    PINLER_MCP_OIDC_BINDINGS: JSON.stringify({ 'company-reader': tenantKey }),
  });
  const jwk = { ...(await exportJWK(publicKey)), kid: 'fixture', alg: 'ES256' };
  const service = oidc(express(), { [customFetch]: async () => Response.json({ keys: [jwk] }) });
  const token = async (aud, sub, scope) =>
    new SignJWT({ scope })
      .setProtectedHeader({ alg: 'ES256', kid: 'fixture' })
      .setAudience(aud)
      .setIssuer(issuer)
      .setIssuedAt()
      .setExpirationTime('1m')
      .setSubject(sub)
      .sign(privateKey);
  assert.match(service.challenge, /oauth-protected-resource/);
  assert.equal(
    await service.resolve(await token(resource, 'company-reader', 'pinler:research')),
    'Bearer ' + tenantKey,
  );
  await assert.rejects(
    service.resolve(await token('https://elsewhere.example', 'company-reader', 'pinler:research')),
  );
  await assert.rejects(service.resolve(await token(resource, 'unknown', 'pinler:research')));
  await assert.rejects(service.resolve(await token(resource, 'company-reader', 'unrelated')));
});
