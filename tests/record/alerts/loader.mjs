// SPDX-License-Identifier: Apache-2.0
// T903, the loader: what the old `AlertSinks` (`apps/api/src/alert-sinks.ts`) makes of `PINLER_ALERT_SINK_MODULES` and
// `PINLER_ALERT_SINK_GRANTS` at the start of a server. Each case starts it once, in a process apart (`loader-child.mjs`),
// and asks it, for some workspaces, which channels it lists, allows and hands out. Made-up modules are written to a
// scratch folder that is removed after; paths in the answers are written `<old>/...` and `<scratch>/...`.
import { execFile } from 'node:child_process';
import { mkdtemp, realpath, rm, writeFile } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { promisify } from 'node:util';
import { caseFile, madeUp } from './messages.mjs';

const run = promisify(execFile);
const child = fileURLToPath(new URL('./loader-child.mjs', import.meta.url));
const at64 = 'a'.repeat(64);
const at65 = 'a'.repeat(65);

function sinkSource(change = {}) {
  const fields = { version: '1', capability: "'receive-research-alert'", id: "'golden-sink'", name: "'Golden sink'",
    deliver: 'async () => {}', ...change };
  const body = Object.entries(fields).filter(([, value]) => value !== undefined).map(([key, value]) => '  ' + key + ': ' + value);
  return 'export default {\n' + body.join(',\n') + ',\n};\n';
}

// Made-up modules, by file name. Each case names the ones it lists.
const madeModules = {
  'golden-sink.mjs': sinkSource(),
  'second-sink.mjs': sinkSource({ id: "'second-sink'", name: "'Second sink'" }),
  'same-id.mjs': sinkSource({ name: "'Same id, other module'" }),
  'version-2.mjs': sinkSource({ version: '2' }),
  'version-text.mjs': sinkSource({ version: "'1'" }),
  'version-missing.mjs': sinkSource({ version: undefined }),
  'capability-other.mjs': sinkSource({ capability: "'receive-alert'" }),
  'capability-missing.mjs': sinkSource({ capability: undefined }),
  'id-missing.mjs': sinkSource({ id: undefined }),
  'id-number.mjs': sinkSource({ id: '42' }),
  'id-empty.mjs': sinkSource({ id: "''" }),
  'id-capitals.mjs': sinkSource({ id: "'Golden-sink'" }),
  'id-digit-first.mjs': sinkSource({ id: "'1-sink'" }),
  'id-dash-first.mjs': sinkSource({ id: "'-sink'" }),
  'id-underscore.mjs': sinkSource({ id: "'golden_sink'" }),
  'id-space-after.mjs': sinkSource({ id: "'golden-sink '" }),
  'id-accented.mjs': sinkSource({ id: "'gólden-sink'" }),
  'id-64.mjs': sinkSource({ id: "'" + at64 + "'" }),
  'id-65.mjs': sinkSource({ id: "'" + at65 + "'" }),
  'id-one-letter.mjs': sinkSource({ id: "'g'" }),
  'id-inbox.mjs': sinkSource({ id: "'inbox'" }),
  'id-local-file.mjs': sinkSource({ id: "'local-file'" }),
  'name-empty.mjs': sinkSource({ name: "''" }),
  'name-spaces.mjs': sinkSource({ name: "'   '" }),
  'name-tab.mjs': sinkSource({ name: "'\\t'" }),
  'name-number.mjs': sinkSource({ name: '42' }),
  'name-missing.mjs': sinkSource({ name: undefined }),
  'name-not-latin.mjs': sinkSource({ name: "'Канал оповещений'" }),
  'name-spaces-around.mjs': sinkSource({ name: "'  Golden sink  '" }),
  'deliver-null.mjs': sinkSource({ deliver: 'null' }),
  'deliver-text.mjs': sinkSource({ deliver: "'deliver'" }),
  'deliver-missing.mjs': sinkSource({ deliver: undefined }),
  'deliver-plain-function.mjs': sinkSource({ deliver: 'function deliver() { return 1; }' }),
  'more-members.mjs': sinkSource({ extra: "'kept by the module'", version: '1.0' }),
  'named-exports.mjs': "export const version = 1;\nexport const capability = 'receive-research-alert';\n"
    + "export const id = 'golden-sink';\nexport const name = 'Golden sink';\nexport async function deliver() {}\n",
  'common.cjs': "module.exports = { version: 1, capability: 'receive-research-alert', id: 'golden-sink', name: 'Golden sink',"
    + ' async deliver() {} };\n',
  'common-default.cjs': "exports.default = { version: 1, capability: 'receive-research-alert', id: 'golden-sink',"
    + " name: 'Golden sink', async deliver() {} };\n",
  'default-null.mjs': 'export default null;\nexport const version = 1;\n',
  'throws.mjs': "throw new Error('The made-up module failed while it loaded.');\n",
};

const tenants = ['main', 'other', 'toString'];
const ids = ['inbox', 'local-file', 'golden-sink', 'second-sink', 'email', 'slack', 'telegram', 'g', at64,
  'unknown-sink', 'Inbox', ' inbox'];
const grantAll = JSON.stringify({ main: ['golden-sink', 'second-sink', 'local-file', 'email', 'slack', 'telegram', at64] });
const bundledSettings = {
  PINLER_ALERT_EMAIL_SMTP_URL: madeUp.smtp, PINLER_ALERT_EMAIL_FROM: madeUp.from, PINLER_ALERT_EMAIL_TO: madeUp.to,
  PINLER_ALERT_SLACK_WEBHOOK_URL: madeUp.webhook, PINLER_ALERT_TELEGRAM_BOT_TOKEN: madeUp.token,
  PINLER_ALERT_TELEGRAM_CHAT_ID: madeUp.chat, PINLER_PUBLIC_URL: madeUp.app,
};

// A module list: bundled channels by folder name, made-up modules by file name, joined with commas.
const listed = (...names) => ({ modules: names });
const shapeCase = (name, file, grants = grantAll) => [name, { ...listed(file), grants }];

const moduleCases = [
  ['nothing set', {}],
  ['an empty module list', { modulesText: '' }],
  ['a module list of commas and spaces', { modulesText: ' , ,, ' }],
  ['the four bundled channels with their settings, granted to main', { ...listed('alert-telegram', 'alert-slack',
    'alert-email', 'alert-file'), grants: grantAll, settings: bundledSettings }],
  ['the bundled channels listed in another order', { ...listed('alert-file', 'alert-email', 'alert-telegram',
    'alert-slack'), grants: grantAll, settings: bundledSettings }],
  ['the bundled email channel without its settings', { ...listed('alert-file', 'alert-email'), grants: grantAll }],
  ['the bundled slack channel without its settings, after email without its settings', { ...listed('alert-slack',
    'alert-email'), grants: grantAll }],
  ['spaces around the names and empty entries between them', { modulesText: '  {golden-sink.mjs} ,, {second-sink.mjs}  ',
    grants: grantAll }],
  ['a module of the right shape', shapeCase('', 'golden-sink.mjs')[1]],
  ['a module of the right shape granted to nobody', { ...listed('golden-sink.mjs') }],
  ['two modules of the right shape', { ...listed('second-sink.mjs', 'golden-sink.mjs'), grants: grantAll }],
  ['two modules with the same id', { ...listed('golden-sink.mjs', 'same-id.mjs'), grants: grantAll }],
  ['the same module listed twice', { ...listed('golden-sink.mjs', 'golden-sink.mjs'), grants: grantAll }],
  ['a module that takes the id of a bundled channel, after it', { ...listed('alert-file', 'id-local-file.mjs'), grants: grantAll }],
  shapeCase('version 2', 'version-2.mjs'),
  shapeCase('version as text', 'version-text.mjs'),
  shapeCase('version missing', 'version-missing.mjs'),
  shapeCase('another capability', 'capability-other.mjs'),
  shapeCase('capability missing', 'capability-missing.mjs'),
  shapeCase('id missing', 'id-missing.mjs'),
  shapeCase('id as a number', 'id-number.mjs'),
  shapeCase('id empty', 'id-empty.mjs'),
  shapeCase('id with a capital', 'id-capitals.mjs'),
  shapeCase('id starting with a digit', 'id-digit-first.mjs'),
  shapeCase('id starting with a dash', 'id-dash-first.mjs'),
  shapeCase('id with an underscore', 'id-underscore.mjs'),
  shapeCase('id with a space after it', 'id-space-after.mjs'),
  shapeCase('id with an accented letter', 'id-accented.mjs'),
  shapeCase('id of 64 characters', 'id-64.mjs'),
  shapeCase('id of 65 characters', 'id-65.mjs'),
  shapeCase('id of one letter', 'id-one-letter.mjs', JSON.stringify({ main: ['g'] })),
  shapeCase('id inbox', 'id-inbox.mjs'),
  shapeCase('name empty', 'name-empty.mjs'),
  shapeCase('name of spaces', 'name-spaces.mjs'),
  shapeCase('name of a tab', 'name-tab.mjs'),
  shapeCase('name as a number', 'name-number.mjs'),
  shapeCase('name missing', 'name-missing.mjs'),
  shapeCase('name that is not Latin', 'name-not-latin.mjs'),
  shapeCase('name with spaces around it', 'name-spaces-around.mjs'),
  shapeCase('deliver null', 'deliver-null.mjs'),
  shapeCase('deliver as text', 'deliver-text.mjs'),
  shapeCase('deliver missing', 'deliver-missing.mjs'),
  shapeCase('deliver as a plain function', 'deliver-plain-function.mjs'),
  shapeCase('more members and version written 1.0', 'more-members.mjs'),
  shapeCase('named exports and no default', 'named-exports.mjs'),
  shapeCase('a CommonJS module', 'common.cjs'),
  shapeCase('a CommonJS module with a default member', 'common-default.cjs'),
  shapeCase('a default export of null', 'default-null.mjs'),
  shapeCase('a module that fails while it loads', 'throws.mjs'),
  ['a module that does not exist', { modulesText: '{missing.mjs}', grants: grantAll }],
  ['a module by package name', { modulesText: '@ever-pinler/alert-sink-file', grants: grantAll }],
  ['a bad module and bad grants at once', { ...listed('version-2.mjs'), grants: '[]' }],
  ['a good module after a bad one', { ...listed('version-2.mjs', 'golden-sink.mjs'), grants: grantAll }],
];

const grantModules = listed('alert-file', 'golden-sink.mjs');
const grantCase = (name, grants, more = []) => [name, { ...grantModules, grants, tenants: more }];

const grantCases = [
  grantCase('grants unset', undefined),
  grantCase('grants empty', ''),
  grantCase('grants of spaces', '   '),
  grantCase('grants {}', '{}'),
  grantCase('grants that are not JSON', 'local-file'),
  grantCase('grants cut short', '{"main":["local-file"'),
  grantCase('grants as a list', '[]'),
  grantCase('grants null', 'null'),
  grantCase('grants 0', '0'),
  grantCase('grants 1', '1'),
  grantCase('grants true', 'true'),
  grantCase('grants false', 'false'),
  grantCase('grants as text', '"main"'),
  grantCase('grants as empty text', '""'),
  grantCase('a workspace given one id as text', '{"main":"local-file"}'),
  grantCase('a workspace given null', '{"main":null}'),
  grantCase('a workspace given an object', '{"main":{"0":"local-file"}}'),
  grantCase('a workspace given no ids', '{"main":[]}'),
  grantCase('one workspace with both channels', '{"main":["local-file","golden-sink"]}'),
  grantCase('an id given twice', '{"main":["local-file","local-file"]}'),
  grantCase('an id with a capital', '{"main":["Local-file"]}'),
  grantCase('an id with an accented letter', '{"main":["lócal-file"]}'),
  grantCase('an id as a number', '{"main":[1]}'),
  grantCase('an id null', '{"main":[null]}'),
  grantCase('an id of 64 characters', '{"main":["' + at64 + '"]}'),
  grantCase('an id of 65 characters', '{"main":["' + at65 + '"]}'),
  grantCase('an id with a space after it', '{"main":["local-file "]}'),
  grantCase('inbox granted', '{"main":["inbox"]}'),
  grantCase('an id nobody installed', '{"main":["unknown-sink"]}'),
  grantCase('one bad id of another workspace refuses all', '{"main":["local-file"],"other":["Bad"]}'),
  grantCase('a workspace name with a space and capitals', '{"Main Team":["local-file"]}', ['Main Team']),
  grantCase('a workspace name that is not Latin', '{"команда":["local-file"]}', ['команда']),
  grantCase('a workspace named __proto__', '{"__proto__":["local-file"]}', ['__proto__']),
  grantCase('a workspace named constructor', '{"constructor":["local-file"]}', ['constructor']),
  grantCase('a workspace named twice: the last wins', '{"main":["local-file"],"main":["golden-sink"]}'),
  grantCase('spaces and new lines around the JSON', ' \n {"main":["local-file"]} \n '),
];

function modulesText(paths, setting) {
  if (setting.modulesText !== undefined) return setting.modulesText.replace(/\{([^}]+)\}/g, (_, file) => paths.made(file));
  if (!setting.modules) return undefined;
  const path = (name) => (name.startsWith('alert-') ? paths.bundled(name) : paths.made(name));
  return setting.modules.map(path).join(',');
}

// Paths of this machine become marks, with forward slashes, in a text or in every text of an answer.
function marked(value, places) {
  if (Array.isArray(value)) return value.map((item) => marked(item, places));
  if (value && typeof value === 'object') {
    const copy = Object.create(null);
    for (const [key, item] of Object.entries(value)) copy[key] = marked(item, places);
    return copy;
  }
  if (typeof value !== 'string') return value;
  let result = value;
  for (const [place, mark] of places) {
    for (const form of [place, place.replaceAll('/', '\\'), place.replaceAll('\\', '/')]) {
      if (result.includes(form)) result = result.replaceAll(form, mark).replaceAll('\\', '/');
    }
  }
  return result;
}

// A bundled message channel reads its settings once, when it loads: a case that lists one gets a process of its own.
const ownProcess = (setting) => /alert-(email|slack|telegram)/.test(JSON.stringify(setting));

function startOf(paths, [, setting]) {
  const modules = modulesText(paths, setting);
  const settings = { ...setting.settings, PINLER_ALERT_FILE_DIR: join(paths.scratch, 'receipts') };
  if (modules !== undefined) settings.PINLER_ALERT_SINK_MODULES = modules;
  if (setting.grants !== undefined) settings.PINLER_ALERT_SINK_GRANTS = setting.grants;
  return { settings, questions: { tenants: [...tenants, ...(setting.tenants ?? [])], ids } };
}

async function startAll(oldRoot, paths, group, number) {
  const file = join(paths.scratch, 'starts-' + number + '.json');
  await writeFile(file, JSON.stringify(group.map((item) => startOf(paths, item))));
  const { stdout } = await run(process.execPath, [child, oldRoot, file], { cwd: oldRoot, windowsHide: true });
  return stdout.trim().split('\n');
}

// The cases made to show a channel beside the inbox. One that shows none means the made-up start does not fit.
const showsAChannel = ['the four bundled channels with their settings, granted to main', 'a module of the right shape',
  'id of 64 characters', 'id of one letter', 'named exports and no default', 'a CommonJS module',
  'a workspace named __proto__', 'a workspace name that is not Latin', 'one workspace with both channels'];

function showsMoreThanTheInbox(line) {
  return Object.values(line.output?.allowed ?? {}).some((allowed) => allowed.length > 1);
}

function caseLine(places, [name, setting], answerLine, start) {
  const settings = {};
  if (start.settings.PINLER_ALERT_SINK_MODULES !== undefined) {
    settings.PINLER_ALERT_SINK_MODULES = marked(start.settings.PINLER_ALERT_SINK_MODULES, places);
  }
  if (setting.grants !== undefined) settings.PINLER_ALERT_SINK_GRANTS = setting.grants;
  if (setting.settings) settings.bundledChannelSettings = 'made up, as in email-start.json, slack-start.json, telegram-start.json';
  return { name, input: [settings, start.questions], ...marked(JSON.parse(answerLine), places) };
}

export async function loaderFiles(tools) {
  const scratch = await realpath(await mkdtemp(join(tmpdir(), 'g26-loader-')));
  try {
    for (const [file, source] of Object.entries(madeModules)) await writeFile(join(scratch, file), source);
    const oldRoot = tools.oldPath('').replace(/[\\/]$/, '');
    const paths = { scratch, made: (file) => join(scratch, file),
      bundled: (folder) => tools.oldPath('packages/plugins/' + folder + '/index.mjs') };
    const cases = [...moduleCases, ...grantCases];
    const groups = [cases.filter((item) => !ownProcess(item[1])), ...cases.filter((item) => ownProcess(item[1])).map((item) => [item])];
    const answered = await Promise.all(groups.map((group, number) => startAll(oldRoot, paths, group, number)));
    const answerOf = new Map(groups.flatMap((group, number) => group.map((item, at) => [item, answered[number][at]])));
    const places = [[scratch, '<scratch>'], [oldRoot, '<old>']];
    const lines = cases.map((item) => caseLine(places, item, answerOf.get(item), startOf(paths, item)));
    for (const line of lines) {
      if (showsAChannel.includes(line.name) && !showsMoreThanTheInbox(line)) {
        throw new Error('The loader case "' + line.name + '" was made to show a channel and shows none.');
      }
    }
    const modules = Object.fromEntries(Object.entries(madeModules).map(([file, source]) => [file, source]));
    tools.file('loader.json', caseFile(['apps/api/src/alert-sinks.ts', 'apps/api/test/alert-sink-plugins.test.mjs'], [
      'Each case starts the old loader once with the settings of `input[0]`, then asks it for every',
      'workspace of `input[1]`: `list` (what the old route of channels shows), `allowed` and `get` (the ids of `input[1]` it',
      'allows and hands out). `error` is the error that stops the start of the server, with its class. A file under',
      '`<scratch>` is one of `modules` below, written as it stands; `<old>` is the old checkout. The error of JSON that does not',
      'parse is the sentence of the JavaScript engine; the Rust lane keeps the refusal, not that sentence. A case that lists a',
      'bundled message channel ran in a process of its own, as those read their settings when they load; the others shared one.',
    ], lines).replace(/\n}\n$/, ',\n"modules":' + JSON.stringify(modules) + '\n}\n'));
    return { loader: lines.length };
  } finally {
    await rm(scratch, { recursive: true, force: true });
  }
}
