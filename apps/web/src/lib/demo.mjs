import { createHash, createHmac, timingSafeEqual } from 'node:crypto';

/** @typedef {{ id: string, label: string, description: string }} DemoRole */
/** @typedef {{ resetHours: number, roles: DemoRole[] }} Demo */

const defaultSignUpUrl = 'https://app.pinler.com/account/sign-in?mode=signup';

export function demoSecret(env = process.env) {
  if (env.PINLER_DEMO !== 'true') return null;
  const secret = env.PINLER_DEMO_SECRET;
  return typeof secret === 'string' && secret.length >= 32 ? secret : null;
}

// The API derives the same key from the shared secret. The browser only ever holds the sealed session cookie.
export function demoAccessKey(secret, roleId) {
  return createHmac('sha256', secret).update('pinler-demo-role:v1\0' + roleId).digest('base64url');
}

export function demoSignUpUrl(env = process.env) {
  const configured = env.PINLER_DEMO_SIGN_UP_URL;
  if (!configured) return defaultSignUpUrl;
  try {
    return new URL(configured).protocol === 'https:' ? configured : defaultSignUpUrl;
  } catch {
    return defaultSignUpUrl;
  }
}

function validRole(role) {
  return role && typeof role.id === 'string' && /^[a-z0-9-]{1,40}$/.test(role.id)
    && typeof role.label === 'string' && typeof role.description === 'string';
}

/** @returns {Promise<Demo | null>} */
export async function readDemo(env = process.env) {
  if (!demoSecret(env)) return null;
  const base = (env.PINLER_API_URL || 'http://127.0.0.1:4310/v1').replace(/\/+$/, '');
  try {
    const response = await fetch(base + '/demo', { cache: 'no-store', redirect: 'error', signal: AbortSignal.timeout(5000) });
    if (!response.ok) return null;
    const body = await response.json();
    if (!Number.isInteger(body?.resetHours) || !Array.isArray(body.roles) || !body.roles.every(validRole)) return null;
    const roles = body.roles.map(({ id, label, description }) => ({ id, label, description }));
    return { resetHours: body.resetHours, roles };
  } catch {
    return null;
  }
}

const digest = (value) => createHash('sha256').update(value).digest();

/**
 * @param {unknown} credential
 * @param {Demo | null} demo
 * @returns {DemoRole | null}
 */
export function demoRoleOf(credential, demo, env = process.env) {
  const secret = demoSecret(env);
  if (!secret || !demo || typeof credential !== 'string') return null;
  const held = digest(credential);
  return demo.roles.find((role) => timingSafeEqual(digest(demoAccessKey(secret, role.id)), held)) ?? null;
}
