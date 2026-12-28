import { randomBytes } from 'node:crypto';
import { mkdir, readFile, writeFile } from 'node:fs/promises';
import { fileURLToPath } from 'node:url';
import { parseEnv } from 'node:util';

const root = new URL('../', import.meta.url);
const local = new URL('.pinler/', root);
await mkdir(local, { recursive: true, mode: 0o700 });
const envFile = new URL('.env', root);
const secret = () => randomBytes(32).toString('base64url');
const lines = [
  "PINLER_API_KEYS='" + JSON.stringify({ local: secret() }) + "'",
  'PINLER_WEB_SESSION_SECRET=' + secret(),
  'PINLER_CREDENTIALS_SECRET=' + secret(),
  'PINLER_POSTGRES_PASSWORD=' + secret(),
  'PINLER_PUBLIC_URL=http://localhost:4311',
];
try {
  await writeFile(envFile, lines.join('\n') + '\n', { flag: 'wx', mode: 0o600 });
} catch (err) {
  if (err.code !== 'EEXIST') throw err;
}
const config = parseEnv(await readFile(envFile, 'utf8'));
const key = JSON.parse(config.PINLER_API_KEYS || '{}').local;
if (typeof key === 'string') {
  // This file is for the local operator. Never echo its contents into CI or service logs.
  await writeFile(new URL('local-access-key', local), key + '\n', { mode: 0o600 });
  console.info('Local sign-in key file: ' + fileURLToPath(new URL('local-access-key', local)));
}
console.info('Configuration file: ' + fileURLToPath(envFile));
