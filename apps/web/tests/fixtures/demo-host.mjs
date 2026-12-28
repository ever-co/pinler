import { spawn } from 'node:child_process';
import { randomBytes } from 'node:crypto';
import { fileURLToPath } from 'node:url';
import { expect } from '@playwright/test';
import { freePort } from './account-host.mjs';

// Starts an API and a web server in demo mode, with the shared secret both of them derive the role keys from.
export async function startDemoHost() {
  const apiPort = await freePort();
  const webPort = await freePort();
  const origin = 'http://127.0.0.1:' + webPort;
  const api = 'http://127.0.0.1:' + apiPort;
  const demo = { PINLER_DEMO: 'true', PINLER_DEMO_SECRET: randomBytes(32).toString('base64url') };
  const services = [];
  function launch(folder, args, env) {
    const child = spawn(process.execPath, args, {
      cwd: fileURLToPath(new URL(folder, import.meta.url)),
      windowsHide: true,
      stdio: 'ignore',
      env: { ...process.env, ...env }
    });
    services.push(child);
  }
  function close() {
    for (const child of services) child.kill();
  }
  launch('../../../api/', ['dist/main.js'], {
    ...demo,
    NODE_ENV: 'test',
    PINLER_API_HOST: '127.0.0.1',
    PINLER_API_PORT: String(apiPort),
    PINLER_DATA_DIR: 'memory://',
    DATABASE_URL: '',
    PINLER_DB_DRIVER: '',
    PINLER_API_KEYS: ''
  });
  launch('../../', ['node_modules/next/dist/bin/next', 'start', '-H', '127.0.0.1', '-p', String(webPort)], {
    ...demo,
    NODE_ENV: 'production',
    PINLER_API_URL: api + '/v1',
    PINLER_PUBLIC_URL: origin,
    PINLER_WEB_SESSION_SECRET: randomBytes(32).toString('base64url'),
    PINLER_CHAT_MODELS: ''
  });
  try {
    await expect
      .poll(
        async () => {
          expect(services.every((child) => child.exitCode === null)).toBe(true);
          return Promise.all(
            [api + '/v1/demo', origin].map((url) =>
              fetch(url)
                .then((response) => response.status)
                .catch(() => 0)
            )
          );
        },
        { timeout: 60_000 }
      )
      .toEqual([200, 200]);
  } catch (error) {
    close();
    throw error;
  }
  return { origin, close };
}
