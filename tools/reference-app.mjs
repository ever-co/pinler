// SPDX-License-Identifier: Apache-2.0
// The old app, running on this computer as the reference for the rewrite.
//
//   node tools/reference-app.mjs start   installs and builds the old code once, then starts it
//   node tools/reference-app.mjs fill    creates the example workspace, once per data folder
//   node tools/reference-app.mjs capture --to <folder>   takes pictures of every page of the filled app
//   node tools/reference-app.mjs stop    stops what `start` started
//   node tools/reference-app.mjs run     the same in the foreground
//
// Options: --old <checkout of the branch old>, --data <folder for its database, keys and logs>,
// --only <sections, with commas> for a few pictures.
// A second app beside the first needs a data folder and ports of its own: set PINLER_REFERENCE_FIRST_PORT=<port> for every
// command, and the app takes that port and the five after it (API, web, agent tools, stand-in, control, mail).
import { spawn } from 'node:child_process';
import { once } from 'node:events';
import { existsSync, openSync } from 'node:fs';
import { mkdir, readFile, writeFile } from 'node:fs/promises';
import { createServer } from 'node:http';
import { join, resolve } from 'node:path';
import { setTimeout as wait } from 'node:timers/promises';
import { fileURLToPath } from 'node:url';
import { parseArgs } from 'node:util';
import { fillAgency } from '../tests/record/reference-app/agency.mjs';
import { takeCaptures } from '../tests/record/reference-app/captures.mjs';
import { workspaceClient } from '../tests/record/reference-app/client.mjs';
import { fillContent } from '../tests/record/reference-app/content.mjs';
import { fillMentions } from '../tests/record/reference-app/mentions.mjs';
import { outsideAnswers, refuseUnknownRequests } from '../tests/record/reference-app/outside.mjs';
import { captureSets } from '../tests/record/reference-app/pages.mjs';
import { fillPeople } from '../tests/record/reference-app/people.mjs';
import { fillPress } from '../tests/record/reference-app/press.mjs';
import { fillProfile } from '../tests/record/reference-app/profile.mjs';
import { fillResearch } from '../tests/record/reference-app/research.mjs';
import { addresses, answersFolder, ports, readKeys, services } from '../tests/record/reference-app/settings.mjs';
import { fillSubmissions } from '../tests/record/reference-app/submissions.mjs';

const repository = resolve(import.meta.dirname, '..');
// The first start creates the database, which takes minutes while other programs build.
const startLimitMs = 360_000;
const { values, positionals } = parseArgs({
  allowPositionals: true,
  options: {
    old: { type: 'string', default: process.env.PINLER_OLD_CODE ?? resolve(repository, '../pinler-old') },
    data: { type: 'string', default: join(repository, '.pinler/reference-app') },
    to: { type: 'string' },
    only: { type: 'string' },
  },
});
const oldCode = resolve(values.old);
const dataFolder = resolve(values.data);
const logFolder = join(dataFolder, 'logs');
const exampleFile = join(dataFolder, 'example.json');

async function runOnce(command, folder) {
  console.info(command + ' in ' + folder);
  const environment = { ...process.env, NEXT_TELEMETRY_DISABLED: '1', TURBO_TELEMETRY_DISABLED: '1' };
  const child = spawn(command, { cwd: folder, shell: true, stdio: 'inherit', env: environment });
  const [code] = await once(child, 'close');
  if (code !== 0) throw new Error(command + ' ended with code ' + code + '.');
}

async function prepareOldCode() {
  if (!existsSync(join(oldCode, 'apps/api/package.json'))) {
    throw new Error('No old code in ' + oldCode + '. Check out the branch old there, or name it with --old.');
  }
  if (!existsSync(join(oldCode, 'node_modules'))) await runOnce('pnpm install --frozen-lockfile --prefer-offline', oldCode);
  const built = ['apps/api/dist/main.js', 'apps/mcp/dist/main.js', 'apps/web/.next/BUILD_ID'];
  const complete = built.every((file) => existsSync(join(oldCode, file)));
  if (!complete) await runOnce('pnpm build', oldCode);
}

async function answers(service) {
  try {
    const response = await fetch(service.ready, { signal: AbortSignal.timeout(5000) });
    await response.body?.cancel();
    return response.status === (service.readyStatus ?? 200);
  } catch {
    return false;
  }
}

async function waitUntilReady(service, child) {
  const limit = Date.now() + startLimitMs;
  while (Date.now() < limit) {
    if (child.exitCode !== null) throw new Error('"' + service.name + '" ended. Read ' + join(logFolder, service.name + '.log'));
    if (await answers(service)) return;
    await wait(250);
  }
  throw new Error('"' + service.name + '" did not answer within ' + startLimitMs / 60_000 + ' minutes.');
}

// Holds the four programs, so `stop` ends exactly the ones that were started here.
async function run() {
  await prepareOldCode();
  const keys = await readKeys(dataFolder);
  await mkdir(logFolder, { recursive: true });
  await mkdir(answersFolder(dataFolder), { recursive: true });
  const children = [];
  let ready = false;

  function shutDown(code) {
    for (const child of children) child.kill();
    process.exit(code);
  }
  const control = createServer((request, response) => {
    if (request.headers.authorization !== 'Bearer ' + keys.secrets.control) {
      response.writeHead(401).end();
      return;
    }
    const stopping = request.method === 'POST' && request.url === '/stop';
    response.end(JSON.stringify({ ready }), () => {
      if (stopping) shutDown(0);
    });
  });
  control.listen(ports.control, '127.0.0.1');
  await once(control, 'listening');
  for (const signal of ['SIGINT', 'SIGTERM']) process.once(signal, () => shutDown(0));

  try {
    for (const service of services({ oldCode, repository, dataFolder, keys })) {
      const log = openSync(join(logFolder, service.name + '.log'), 'a');
      const child = spawn(process.execPath, service.arguments, { cwd: service.folder, env: service.environment,
        stdio: ['ignore', log, log], windowsHide: true });
      children.push(child);
      await waitUntilReady(service, child);
      console.info(service.name + ' is ready');
    }
  } catch (error) {
    console.error(error.message);
    shutDown(1);
  }
  ready = true;
  for (const child of children) {
    child.once('exit', () => {
      console.error('One of the programs ended, so the others are stopped too. Read ' + logFolder);
      shutDown(1);
    });
  }
}

async function askControl(method, path) {
  const keys = await readKeys(dataFolder);
  try {
    const response = await fetch(addresses.control + path, { method, signal: AbortSignal.timeout(5000),
      headers: { authorization: 'Bearer ' + keys.secrets.control } });
    if (!response.ok) throw new Error('Port ' + ports.control + ' belongs to a reference app with other keys.');
    return await response.json();
  } catch (error) {
    if (error.message === 'fetch failed') return null;
    throw error;
  }
}

async function start() {
  if (await askControl('GET', '/')) {
    console.info('The reference app is already running at ' + addresses.web);
    return;
  }
  await prepareOldCode();
  await mkdir(logFolder, { recursive: true });
  const log = openSync(join(logFolder, 'run.log'), 'a');
  const child = spawn(process.execPath, [fileURLToPath(import.meta.url), 'run', '--old', oldCode, '--data', dataFolder],
    { cwd: repository, detached: true, stdio: ['ignore', log, log], windowsHide: true });
  while (child.exitCode === null) {
    const state = await askControl('GET', '/');
    if (state?.ready) {
      child.unref();
      console.info('Web app:     ' + addresses.web + '\nAPI:         ' + addresses.api + '/v1\nAgent tools: ' + addresses.tools
        + '\nStand-in:    ' + addresses.standIn + '/_standin/received\nKeys:        ' + join(dataFolder, 'keys.json'));
      return;
    }
    await wait(500);
  }
  throw new Error('The reference app did not start. Read ' + join(logFolder, 'run.log'));
}

async function stop() {
  const answer = await askControl('POST', '/stop');
  console.info(answer ? 'The reference app is stopped.' : 'The reference app was not running.');
}

async function moveBack() {
  const history = join(repository, 'tests/record/reference-app/history.mjs');
  const mover = spawn(process.execPath, [history, join(dataFolder, 'database')],
    { cwd: join(oldCode, 'apps/api'), stdio: 'inherit' });
  const [code] = await once(mover, 'close');
  if (code !== 0) throw new Error('The example could not be moved back in time.');
}

// Creates everything through the old API, then stops the app for a moment to move parts of it back in time.
async function fill() {
  await start();
  if (existsSync(exampleFile)) {
    console.info('The example workspace exists already.');
    return;
  }
  const keys = await readKeys(dataFolder);
  const studio = workspaceClient(keys.workspaces.studio);
  if ((await studio.get('projects')).length) {
    throw new Error('An earlier fill stopped halfway. Run stop, remove ' + join(dataFolder, 'database') + ' and fill again.');
  }
  const { id } = await fillResearch(studio);
  await fillProfile(studio, id);
  await fillContent(studio, id, outsideAnswers(dataFolder));
  await fillMentions(studio, id);
  const { report, badge } = await fillSubmissions(studio, id);
  await fillPress(studio, id);
  const { id: emptyProject } = await workspaceClient(keys.workspaces.empty).post('projects', { name: 'Fresh project', domain: 'fresh.example.com' });
  const agencyReport = await fillAgency({ agency: studio, client: workspaceClient(keys.workspaces.client) }, id);
  const { invitation, sharedWorkspace } = await fillPeople(dataFolder);
  await refuseUnknownRequests();
  await stop();
  await moveBack();
  await start();
  await writeFile(exampleFile, JSON.stringify({ project: id, emptyProject, report, badge, agencyReport, invitation, sharedWorkspace }, null, 2) + '\n');
  console.info('Example:     ' + addresses.web + '/projects/' + id + '/overview');
}

// Every example has other ids, and what stands after # can open a workspace.
function addressWithoutIds(path) {
  const isId = (segment) => segment.length >= 24;
  return path.split('#')[0].split('/').map((segment) => (isId(segment) ? '{id}' : segment)).join('/');
}

// What a lane that builds screens looks at first.
const firstLook = {
  overview: 'the frame with its navigation, the figures and the panels every other section uses',
  mentions: 'the largest section: lists that show one entry at a time, filters, forms inside a panel',
  content: 'the states of an article, the approval and what is published where',
  submissions: 'the steps from the form of a product to a sent entry',
  research: 'the form that changes with the provider and the kind of check',
};

function indexPage(pages) {
  const cell = (shots) => shots.flatMap(({ theme, files }) =>
    files.map((file, part) => '[' + theme + (part ? ' ' + (part + 1) : '') + '](' + file + ')')).join(' ');
  const row = ([state, shots]) => {
    const at = (width) => cell(shots.filter((shot) => shot.width === width));
    return '| ' + [state, '`' + shots[0].path + '`', at(1440), at(375)].join(' | ') + ' |';
  };
  const sections = [...Map.groupBy(pages, ({ section }) => section)].map(([section, shots]) => {
    const states = [...Map.groupBy(shots, ({ state }) => state)];
    return ['## ' + section, '', '| State | Address | 1440 px | 375 px |', '|---|---|---|---|', ...states.map(row), ''].join('\n');
  });
  const first = Object.entries(firstLook).map(([section, why]) => '- [' + section + '](#' + section + '): ' + why + '.');
  return ['# Pictures of the old app', '',
    'Every page of the old web app with made-up data, taken by `node tools/reference-app.mjs capture --to <folder>`. Do not edit this',
    'page. `index.json` lists the same pictures for a program.', '',
    'A state that ends in `-open` has every panel of the page open. `-entry1` and so on are the entries of a list that shows one at a',
    'time, in the light theme only. A page longer than 8,000 px is cut into pieces. `empty` is a new project, `full` the example.', '',
    'Look at these five first:', '', ...first, '', ...sections].join('\n');
}

// With --only, the pages taken earlier stay in the index.
async function writeIndex(folder, taken, only) {
  const file = join(folder, 'index.json');
  const earlier = only && existsSync(file) ? JSON.parse(await readFile(file, 'utf8')) : [];
  const kept = earlier.filter(({ section }) => !only.includes(section));
  const shown = taken.map(({ path, ...shot }) => ({ ...shot, path: addressWithoutIds(path) }));
  const name = ({ section, state, width, theme }) => [section, state, 10_000 - width, theme].join(' ');
  const pages = [...kept, ...shown].sort((left, right) => name(left).localeCompare(name(right)));
  await writeFile(file, JSON.stringify(pages, null, 1) + '\n');
  await writeFile(join(folder, 'README.md'), indexPage(pages));
}

async function capture() {
  if (!values.to) throw new Error('Name the folder for the pictures with --to.');
  if (!existsSync(exampleFile)) throw new Error('Run fill first: the pictures show its example workspace.');
  await start();
  const sets = await captureSets(await readKeys(dataFolder), JSON.parse(await readFile(exampleFile, 'utf8')));
  const folder = resolve(values.to);
  const only = values.only?.split(',');
  const { index, problems } = await takeCaptures({ oldCode, dataFolder, folder, sets, only });
  await refuseUnknownRequests();
  await writeIndex(folder, index, only);
  console.info(index.length + ' pages captured in ' + folder);
  if (problems.length) throw new Error(problems.length + ' pages could not be captured:\n' + problems.join('\n'));
}

const commands = { start, fill, capture, stop, run };
const command = commands[positionals[0]];
if (!command) {
  console.error('Use one of: ' + Object.keys(commands).join(', '));
  process.exit(2);
}
try {
  await command();
} catch (error) {
  console.error(error.message);
  process.exit(1);
}
