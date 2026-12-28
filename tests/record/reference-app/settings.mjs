// SPDX-License-Identifier: Apache-2.0
// The addresses, keys and environment the old app gets when it runs as the reference.
import { createHash, randomBytes } from 'node:crypto';
import { existsSync, readFileSync, readdirSync } from 'node:fs';
import { mkdir, readFile, writeFile } from 'node:fs/promises';
import { join, resolve } from 'node:path';

const host = '127.0.0.1';
export const ports = { api: 24310, web: 24311, tools: 24312, standIn: 24313, control: 24314, mail: 24325 };
// A second reference app beside the first: PINLER_REFERENCE_FIRST_PORT gives it six ports in a row, in the order above.
const firstPort = process.env.PINLER_REFERENCE_FIRST_PORT;
if (firstPort !== undefined) {
  const first = Number(firstPort);
  const fits = Number.isInteger(first) && first >= 1024 && first <= 65_530;
  if (!fits) throw new Error('PINLER_REFERENCE_FIRST_PORT must be a whole number from 1024 to 65530.');
  for (const [place, name] of Object.keys(ports).entries()) ports[name] = first + place;
}
export const addresses = {
  api: 'http://' + host + ':' + ports.api,
  web: 'http://' + host + ':' + ports.web,
  tools: 'http://' + host + ':' + ports.tools + '/mcp',
  standIn: 'http://' + host + ':' + ports.standIn,
  control: 'http://' + host + ':' + ports.control,
  mail: 'smtp://' + host + ':' + ports.mail,
};
// One made-up workspace per purpose: full, empty, a client of the agency, one with a small monthly limit.
export const workspaces = ['studio', 'empty', 'client', 'limited'];
const meteredRunLimits = { '*': 500, limited: 2 };
const providerFixtures = ['rank-evidence.cjs', 'metered-sample.cjs', 'news-sample.cjs', 'video-sample.cjs'];
const secretNames = ['credentials', 'session', 'auth', 'relay', 'googleClient', 'control'];
export const answersFolder = (dataFolder) => join(dataFolder, 'answers');
const newSecret = () => randomBytes(32).toString('base64url');

// Made once and kept, so a restart opens the same database with the same keys.
export async function readKeys(dataFolder) {
  const file = join(dataFolder, 'keys.json');
  if (existsSync(file)) return JSON.parse(await readFile(file, 'utf8'));
  const keys = {
    workspaces: Object.fromEntries(workspaces.map((name) => [name, newSecret()])),
    secrets: Object.fromEntries(secretNames.map((name) => [name, newSecret()])),
  };
  await mkdir(dataFolder, { recursive: true });
  await writeFile(file, JSON.stringify(keys, null, 2) + '\n', { mode: 0o600 });
  return keys;
}

// Only what a program needs to run. Real keys of this computer never reach the old app.
function systemEnvironment() {
  const kept = /^(path|systemroot|comspec|temp|tmp|tmpdir|home|userprofile|localappdata|appdata|lang|lc_all|tz)$/i;
  return Object.fromEntries(Object.entries(process.env).filter(([name]) => kept.test(name)));
}

// The clients the stand-in knows, under the names of the settings that hold them.
function identityEnvironment(repository) {
  const file = join(repository, 'tests/standin/reference-app/identity.exchanges.json');
  const { 'ever-id': everId, ...social } = JSON.parse(readFileSync(file, 'utf8')).identity;
  const prefixes = Object.entries(social).map(([name, client]) => ['PINLER_AUTH_' + name.toUpperCase(), client]);
  const clients = [['PINLER_EVER_ID', everId], ...prefixes].flatMap(([prefix, { clientId, clientSecret }]) =>
    [[prefix + '_CLIENT_ID', clientId], [prefix + '_CLIENT_SECRET', clientSecret]]);
  return { PINLER_EVER_ID_ISSUER: everId.issuer, ...Object.fromEntries(clients) };
}

function apiEnvironment({ oldCode, repository, dataFolder, keys }) {
  const destinations = join(repository, 'tests/standin/reference-app/destinations');
  const fixture = (name) => join(oldCode, 'apps/web/tests/fixtures', name);
  return {
    ...systemEnvironment(),
    NODE_ENV: 'test',
    PINLER_STANDIN_URL: addresses.standIn,
    PINLER_API_HOST: host,
    PINLER_API_PORT: String(ports.api),
    PINLER_DATA_DIR: join(dataFolder, 'database'),
    PINLER_API_KEYS: JSON.stringify(keys.workspaces),
    PINLER_METERED_RUN_LIMITS: JSON.stringify(meteredRunLimits),
    PINLER_CREDENTIALS_SECRET: keys.secrets.credentials,
    PINLER_PROVIDER_MODULES: providerFixtures.map(fixture).join(','),
    PINLER_REPORT_DEFINITIONS: join(oldCode, 'apps/api/test/fixtures/source-availability-report.json'),
    PINLER_DESTINATION_FILES: readdirSync(destinations).map((name) => join(destinations, name)).join(','),
    // The old app sends one entry a day per account. The example needs two at once.
    PINLER_SUBMISSION_SENDS_PER_DAY: '20',
    PINLER_ALERT_SINK_MODULES: join(oldCode, 'packages/plugins/alert-file/index.mjs'),
    PINLER_ALERT_SINK_GRANTS: JSON.stringify({ studio: ['local-file'] }),
    PINLER_ALERT_FILE_DIR: join(dataFolder, 'alerts'),
    PINLER_GOOGLE_OAUTH_CLIENT_ID: 'local-google-client',
    PINLER_GOOGLE_OAUTH_CLIENT_SECRET: keys.secrets.googleClient,
    PINLER_GOOGLE_REDIRECT_URI: addresses.web + '/oauth/google/callback',
    PINLER_AUTH_URL: addresses.web,
    PINLER_AUTH_SECRET: keys.secrets.auth,
    PINLER_AUTH_RELAY_SECRET: keys.secrets.relay,
    PINLER_AUTH_MAGIC_LINK: 'true',
    PINLER_AUTH_EMAIL_PASSWORD: 'true',
    PINLER_AUTH_SMTP_URL: addresses.mail,
    PINLER_AUTH_EMAIL_FROM: 'Pinler <research@example.test>',
    PINLER_ANONYMOUS_START: 'true',
    ...identityEnvironment(repository),
  };
}

function webEnvironment({ keys }) {
  const keyHash = (key) => createHash('sha256').update(key).digest('hex');
  const chatModel = { origin: addresses.standIn, model: 'fixture-router' };
  return {
    ...systemEnvironment(),
    NODE_ENV: 'production',
    NEXT_TELEMETRY_DISABLED: '1',
    PINLER_API_URL: addresses.api + '/v1',
    PINLER_PUBLIC_URL: addresses.web,
    PINLER_WEB_SESSION_SECRET: keys.secrets.session,
    PINLER_AUTH_RELAY_SECRET: keys.secrets.relay,
    PINLER_CHAT_MODELS: JSON.stringify({ [keyHash(keys.workspaces.studio)]: chatModel }),
    PINLER_TERMS_URL: 'https://pinler.example/terms',
    PINLER_PRIVACY_URL: 'https://pinler.example/privacy',
  };
}

function toolsEnvironment() {
  return {
    ...systemEnvironment(),
    PINLER_API_URL: addresses.api + '/v1',
    PINLER_PUBLIC_URL: addresses.web,
    PINLER_MCP_HOST: host,
    PINLER_MCP_PORT: String(ports.tools),
  };
}

export function services(context) {
  const { oldCode, repository, dataFolder } = context;
  const outside = new URL('../../standin/outside.mjs', import.meta.url).href;
  const exchanges = resolve(repository, 'tests/standin/reference-app');
  return [
    { name: 'stand-in', folder: repository, environment: systemEnvironment(), ready: addresses.standIn + '/_standin/health',
      arguments: ['tests/standin/main.mjs', '--port', String(ports.standIn), '--mail-port', String(ports.mail), exchanges,
        answersFolder(dataFolder)] },
    { name: 'api', folder: join(oldCode, 'apps/api'), environment: apiEnvironment(context), ready: addresses.api + '/health',
      arguments: ['--import', outside, 'dist/main.js'] },
    { name: 'web', folder: join(oldCode, 'apps/web'), environment: webEnvironment(context), ready: addresses.web,
      arguments: ['node_modules/next/dist/bin/next', 'start', '-H', host, '-p', String(ports.web)] },
    { name: 'tools', folder: join(oldCode, 'apps/mcp'), environment: toolsEnvironment(), ready: addresses.tools, readyStatus: 405,
      arguments: ['dist/main.js'] },
  ];
}
