import { spawn } from 'node:child_process';
import { randomBytes } from 'node:crypto';
import { once } from 'node:events';
import { createServer } from 'node:net';
import { fileURLToPath } from 'node:url';
import { expect } from '@playwright/test';
import { testIssuer, testMailbox } from '../../../api/test/fixtures/account-identity.mjs';

export async function freePort() {
  const socket = createServer();
  socket.listen(0, '127.0.0.1');
  await once(socket, 'listening');
  const port = socket.address().port;
  await new Promise((resolve) => socket.close(resolve));
  return port;
}

export async function startAccountHost({ magicLink = true, emailPassword = true, social = [] } = {}) {
  const issuer = await testIssuer(),
    mailbox = await testMailbox();
  const apiPort = await freePort(),
    webPort = await freePort();
  const origin = 'http://127.0.0.1:' + webPort,
    api = 'http://127.0.0.1:' + apiPort;
  const relay = randomBytes(36).toString('hex'),
    operator = randomBytes(36).toString('base64url');
  const services = [];
  function launch(folder, args, env) {
    const child = spawn(process.execPath, args, {
      cwd: fileURLToPath(new URL(folder, import.meta.url)),
      windowsHide: true,
      stdio: 'ignore',
      env: { ...process.env, ...env }
    });
    services.push(child);
    return child;
  }
  async function close() {
    for (const child of services) child.kill();
    await issuer.close();
    await mailbox.close();
  }
  try {
    const socialSettings = Object.fromEntries(
      social.flatMap((id) => [
        ['PINLER_AUTH_' + id.toUpperCase() + '_CLIENT_ID', 'fixture-' + id],
        ['PINLER_AUTH_' + id.toUpperCase() + '_CLIENT_SECRET', randomBytes(32).toString('hex')]
      ])
    );
    launch('../../../api/', ['dist/main.js'], {
      ...socialSettings,
      NODE_ENV: 'test',
      PINLER_API_HOST: '127.0.0.1',
      PINLER_API_PORT: String(apiPort),
      PINLER_DATA_DIR: 'memory://',
      DATABASE_URL: '',
      PINLER_DB_DRIVER: '',
      PINLER_API_KEYS: JSON.stringify({ operator }),
      PINLER_METERED_RUN_LIMITS: JSON.stringify({ operator: 0 }),
      PINLER_AUTH_MAGIC_LINK: magicLink ? 'true' : 'false',
      PINLER_AUTH_EMAIL_PASSWORD: emailPassword ? 'true' : 'false',
      PINLER_AUTH_URL: origin,
      PINLER_AUTH_SECRET: randomBytes(40).toString('base64url'),
      PINLER_AUTH_RELAY_SECRET: relay,
      PINLER_AUTH_SMTP_URL: mailbox.url,
      PINLER_AUTH_EMAIL_FROM: 'Pinler <research@example.test>',
      PINLER_EVER_ID_ISSUER: issuer.origin,
      PINLER_EVER_ID_CLIENT_ID: 'pinler',
      PINLER_EVER_ID_CLIENT_SECRET: 'fixture-client-secret'
    });
    const webSecret = randomBytes(32).toString('base64url');
    const startWeb = (models) => launch(
      '../../',
      ['node_modules/next/dist/bin/next', 'start', '-H', '127.0.0.1', '-p', String(webPort)],
      {
        NODE_ENV: 'production',
        PINLER_API_URL: api + '/v1',
        PINLER_PUBLIC_URL: origin,
        PINLER_AUTH_RELAY_SECRET: relay,
        PINLER_WEB_SESSION_SECRET: webSecret,
        PINLER_CHAT_MODELS: '',
        PINLER_CHAT_WORKSPACES: JSON.stringify(models)
      }
    );
    let web = startWeb({});
    const ready = () => expect
      .poll(
        async () => {
          expect(services.every((child) => child.exitCode === null)).toBe(true);
          return Promise.all(
            [api + '/health', origin].map((url) =>
              fetch(url)
                .then((r) => r.status)
                .catch(() => 0)
            )
          );
        },
        { timeout: 35_000 }
      )
      .toEqual([200, 200]);
    await ready();
    async function configureWorkspaceModels(models) {
      const stopped = once(web, 'exit');
      web.kill();
      await stopped;
      services.splice(services.indexOf(web), 1);
      web = startWeb(models);
      await ready();
    }
    return { origin, api, issuer, mailbox, operator, configureWorkspaceModels, close };
  } catch (error) {
    await close();
    throw error;
  }
}
