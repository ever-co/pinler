// SPDX-License-Identifier: Apache-2.0
// T1701: every way a module file named in one of the four settings can be right or wrong, each started against the
// built old API. A good start gives the lists the old API shows; a bad one its exit code and the error that ended it.
import { join } from 'node:path';
import { corpus, fromFolder, marker } from './marks.mjs';
import { startOldApi, tenant } from './old-api.mjs';

const at = (name) => join(corpus, name);
const list = (...entries) => entries.join(',');
const providersFolder = 'packages/providers/dist';
const apiFolder = 'apps/api/dist';

// `row` names the row of the table in US1 of the spec that the case pins.
function casesOf(oldCode) {
  const fromProviders = (name) => fromFolder(oldCode, providersFolder, name);
  const fromApi = (name) => fromFolder(oldCode, apiFolder, name);
  const good = [
    { name: 'nothing set', row: 'Value', settings: {} },
    { name: 'each kind as CommonJS, two providers in their listed order, a granted channel', row: 'Formats; Order of loading; Export',
      settings: { PINLER_PROVIDER_MODULES: list(at('provider.cjs'), at('provider-default.cjs')),
        PINLER_WRITER_MODULES: at('writer.cjs'), PINLER_RULE_MODULES: at('rules.cjs'),
        PINLER_ALERT_SINK_MODULES: at('sink.cjs'), PINLER_ALERT_SINK_GRANTS: JSON.stringify({ [tenant]: ['acme-sink'] }) } },
    { name: 'each kind as an ES module, one rule id in both lists, an opt-in page rule', row: 'Formats; Export; One id twice',
      settings: { PINLER_PROVIDER_MODULES: at('provider-named.mjs'), PINLER_WRITER_MODULES: at('writer.mjs'),
        PINLER_RULE_MODULES: at('rules.mjs'), PINLER_ALERT_SINK_MODULES: at('sink.mjs'),
        PINLER_ALERT_SINK_GRANTS: JSON.stringify({ [tenant]: ['acme-pager', 'acme-not-installed'] }) } },
    { name: 'entries are trimmed and empty ones dropped', row: 'Value',
      settings: { PINLER_PROVIDER_MODULES: ' , ' + at('provider.cjs') + ' ,, ', PINLER_WRITER_MODULES: ',', PINLER_RULE_MODULES: ' ' } },
    { name: 'package names found from the folder of the providers package and from the root', row: 'Entry',
      settings: { PINLER_RULE_MODULES: list('cheerio', 'typescript') } },
    { name: 'relative entries read from the folder of each loader', row: 'Relative entry',
      settings: { PINLER_PROVIDER_MODULES: fromProviders('provider.cjs'), PINLER_ALERT_SINK_MODULES: fromApi('sink.cjs'),
        PINLER_ALERT_SINK_GRANTS: JSON.stringify({ [tenant]: ['acme-sink'] }) } },
    { name: 'one file in two settings', row: 'One file in two settings',
      settings: { PINLER_PROVIDER_MODULES: at('provider-and-writer.cjs'), PINLER_WRITER_MODULES: at('provider-and-writer.cjs') } },
    { name: 'rules modules without an array', row: 'Export',
      settings: { PINLER_RULE_MODULES: list(at('rules-default-only.mjs'), at('rules-empty.cjs')) } },
    { name: 'a TypeScript file', row: 'Formats (kept, never promised)', settings: { PINLER_WRITER_MODULES: at('writer-typed.ts') } },
    { name: 'ids and names at the edges the old loaders take', row: 'Names; ids of 034 "Nothing removed"',
      settings: { PINLER_PROVIDER_MODULES: list(at('provider-id-2.cjs'), at('provider-id-64.cjs')),
        PINLER_WRITER_MODULES: at('writer-id-64.cjs'), PINLER_RULE_MODULES: at('rules-id-edges.cjs'),
        PINLER_ALERT_SINK_MODULES: list(at('sink-id-1.cjs'), at('sink-id-64.cjs')),
        PINLER_ALERT_SINK_GRANTS: JSON.stringify({ [tenant]: ['a', 's' + 't'.repeat(63)] }) } },
  ];
  const bad = [
    { name: 'a missing file', row: 'A bad module', evaluates: false, settings: { PINLER_PROVIDER_MODULES: at('missing.cjs') } },
    { name: 'a missing package', row: 'A bad module', settings: { PINLER_PROVIDER_MODULES: '@acme/pinler-provider' } },
    { name: 'a package that lies only beside the API, named for providers', row: 'Entry',
      settings: { PINLER_PROVIDER_MODULES: 'nodemailer' } },
    { name: 'a package that lies only beside the providers, named for channels', row: 'Entry',
      settings: { PINLER_ALERT_SINK_MODULES: 'cheerio' } },
    { name: 'a package beside the API named for channels is found and refused', row: 'Entry',
      settings: { PINLER_ALERT_SINK_MODULES: 'nodemailer' } },
    { name: 'a relative entry is never read from the working folder', row: 'Relative entry',
      settings: { PINLER_PROVIDER_MODULES: './provider.cjs' }, cwd: corpus },
    { name: 'a syntax error', row: 'A bad module', evaluates: false, settings: { PINLER_WRITER_MODULES: at('writer-syntax.cjs') } },
    { name: 'a top-level await', row: 'Formats', evaluates: false, settings: { PINLER_WRITER_MODULES: at('writer-await.mjs') } },
    { name: 'a throw while loading', row: 'A bad module', settings: { PINLER_PROVIDER_MODULES: at('provider-throws.cjs') } },
    { name: 'an exit while loading', row: 'A bad module', settings: { PINLER_PROVIDER_MODULES: at('provider-exits.cjs') } },
    { name: 'a wrong version', row: 'A bad module', settings: { PINLER_WRITER_MODULES: at('writer-version-2.cjs') } },
    { name: 'a missing member', row: 'A bad module', settings: { PINLER_PROVIDER_MODULES: at('provider-no-configured.cjs') } },
    { name: 'a writing model without credential fields', row: 'A bad module',
      settings: { PINLER_WRITER_MODULES: at('writer-no-credential-fields.cjs') } },
    { name: 'a provider without operations', row: 'A bad module', settings: { PINLER_PROVIDER_MODULES: at('provider-no-operations.cjs') } },
    { name: 'a bad id', row: 'A bad module', settings: { PINLER_PROVIDER_MODULES: at('provider-bad-id.cjs') } },
    { name: 'an id with an accented letter', row: 'A bad module', settings: { PINLER_PROVIDER_MODULES: at('provider-accented-id.cjs') } },
    { name: 'a provider id of one sign', row: 'Names', settings: { PINLER_PROVIDER_MODULES: at('provider-id-1.cjs') } },
    { name: 'a provider id of 65 signs', row: 'Names', settings: { PINLER_PROVIDER_MODULES: at('provider-id-65.cjs') } },
    { name: 'a writing model id of 65 signs', row: 'Names', settings: { PINLER_WRITER_MODULES: at('writer-id-65.cjs') } },
    { name: 'a page rule id of one sign', row: 'Names', settings: { PINLER_RULE_MODULES: at('rules-id-1.cjs') } },
    { name: 'a channel id of 65 signs', row: 'Names', settings: { PINLER_ALERT_SINK_MODULES: at('sink-id-65.cjs') } },
    { name: 'an id taken by another module', row: 'One id twice',
      settings: { PINLER_PROVIDER_MODULES: list(at('provider.cjs'), at('provider-same-id.cjs')) } },
    { name: 'the same file twice in one setting', row: 'One id twice',
      settings: { PINLER_PROVIDER_MODULES: list(at('provider.cjs'), at('provider.cjs')) } },
    { name: 'the id of the built-in provider', row: 'Built-in ids', settings: { PINLER_PROVIDER_MODULES: at('provider-builtin-id.cjs') } },
    { name: 'the id of the built-in writing model', row: 'Built-in ids', settings: { PINLER_WRITER_MODULES: at('writer-builtin-id.cjs') } },
    { name: 'the id of a built-in page rule', row: 'Built-in ids', settings: { PINLER_RULE_MODULES: at('rules-builtin-id.cjs') } },
    { name: 'the channel id inbox', row: 'Built-in ids', settings: { PINLER_ALERT_SINK_MODULES: at('sink-inbox.cjs') } },
    { name: 'the same channel twice', row: 'One id twice', settings: { PINLER_ALERT_SINK_MODULES: list(at('sink.cjs'), at('sink.cjs')) } },
    { name: 'a channel with a blank name', row: 'Names', settings: { PINLER_ALERT_SINK_MODULES: at('sink-blank-name.cjs') } },
    { name: 'a channel without its capability', row: 'A bad module', settings: { PINLER_ALERT_SINK_MODULES: at('sink-no-capability.cjs') } },
    { name: 'a channel of version 2', row: 'A bad module', settings: { PINLER_ALERT_SINK_MODULES: at('sink-version-2.cjs') } },

    { name: 'a built-in id and version 2: shape before id', row: 'Order of checks',
      settings: { PINLER_PROVIDER_MODULES: at('provider-builtin-id-version-2.cjs') } },
    { name: 'a built-in id and no call estimate: id before metering', row: 'Order of checks',
      settings: { PINLER_PROVIDER_MODULES: at('provider-builtin-id-unplanned.cjs') } },
    { name: 'per call without metered', row: 'Order of checks', settings: { PINLER_PROVIDER_MODULES: at('provider-per-call-unmetered.cjs') } },
    { name: 'per call without a call estimate', row: 'Order of checks',
      settings: { PINLER_PROVIDER_MODULES: at('provider-per-call-unplanned.cjs') } },
    { name: 'a page rule without inspect, with optIn as text and a bad id: the function first', row: 'Order of checks',
      settings: { PINLER_RULE_MODULES: at('rules-no-inspect.cjs') } },
    { name: 'a page rule with optIn as text and a bad id: optIn before the id', row: 'Order of checks',
      settings: { PINLER_RULE_MODULES: at('rules-opt-in-text.cjs') } },
    { name: 'a page rule of version 2', row: 'Order of checks', settings: { PINLER_RULE_MODULES: at('rules-version-2.cjs') } },
    { name: 'one page rule id twice in one list', row: 'One id twice', settings: { PINLER_RULE_MODULES: at('rules-twice.cjs') } },
    { name: 'a recommendation rule without evaluate', row: 'Order of checks', settings: { PINLER_RULE_MODULES: at('rules-no-evaluate.cjs') } },
    { name: 'page rules of a file before its recommendation rules', row: 'Order of checks',
      settings: { PINLER_RULE_MODULES: at('rules-both-bad.cjs') } },
    { name: 'a bad rules module and a bad writing model: rules load first', row: 'Order of loading',
      settings: { PINLER_RULE_MODULES: at('rules-version-2.cjs'), PINLER_WRITER_MODULES: at('writer-version-2.cjs') } },
    { name: 'a bad writing model and a bad provider: writing models load first', row: 'Order of loading',
      settings: { PINLER_WRITER_MODULES: at('writer-version-2.cjs'), PINLER_PROVIDER_MODULES: at('provider-no-configured.cjs') } },
    { name: 'a bad provider and a bad channel: providers load first', row: 'Order of loading',
      settings: { PINLER_PROVIDER_MODULES: at('provider-no-configured.cjs'), PINLER_ALERT_SINK_MODULES: at('sink-inbox.cjs') } },
    { name: 'the first bad entry of a setting stops it, the next one is never read', row: 'Order of loading',
      settings: { PINLER_PROVIDER_MODULES: list(at('provider-no-configured.cjs'), at('provider-throws.cjs')) } },
    { name: 'a good entry before a bad one is read first', row: 'Order of loading',
      settings: { PINLER_PROVIDER_MODULES: list(at('provider.cjs'), at('provider-no-configured.cjs')) } },
  ];
  return [...good.map((test) => ({ ...test, runs: true })), ...bad.map((test) => ({ ...test, runs: false }))];
}

// The line of standard error that names the error, as an operator sees it first.
function headline(stderr) {
  return stderr.split(/\r?\n/).find((line) => /^[A-Za-z]*Error( \[[A-Z_]+\])?: /.test(line)) ?? null;
}

async function listsOf(api, builtIn) {
  const providers = (await api.request('GET', '/v1/providers')).body;
  const writers = (await api.request('GET', '/v1/writers')).body;
  const project = (await api.request('POST', '/v1/projects', { name: 'Acme', domain: 'example.com', market: 'US' })).body;
  const alertSinks = (await api.request('GET', '/v1/projects/' + project.id + '/alert-sinks')).body;
  const audit = providers.find((provider) => provider.id === 'page-audit');
  const optionalPageRules = audit.operations.audit.fields.find((field) => field.name === 'pageRule').options;
  const added = builtIn ? providers.filter((provider) => !builtIn.includes(provider.id)) : [];
  return { providerIds: providers.map(({ id }) => id), addedProviders: added, writers, optionalPageRules,
    ...(await api.registries()), alertSinks };
}

async function recordCase(oldCode, marked, test, builtIn) {
  const started = await startOldApi(oldCode, { settings: test.settings, cwd: test.cwd });
  const settings = Object.fromEntries(Object.entries(test.settings).map(([key, value]) => [key, marked(value)]));
  const where = { name: test.name, row: test.row, settings, cwd: test.cwd ? marked(test.cwd) : '<old>' };
  if (started.ended) {
    const { exit, error, stderr, notes, folder } = started.ended;
    const seen = error && { name: error.name, code: error.code, message: marked(error.message, folder) };
    return { ...where, exit, error: seen, printed: headline(marked(stderr, folder)), evaluated: notes };
  }
  const { api } = started;
  try {
    return { ...where, exit: 'running', ...(await listsOf(api, builtIn)), evaluated: api.notes() };
  } finally {
    await api.stop();
  }
}

// A case that proves less than its name: a good start that ended, a bad one that ran, or a module that never ran.
function provePart(test, line) {
  const running = line.exit === 'running';
  if (test.runs !== running) throw new Error(test.name + (running ? ' was meant to stop and ran.' : ' was meant to run and stopped: ') + JSON.stringify(line.error));
  const namesModule = Object.values(line.settings).some((value) => value.includes('<corpus'));
  if (namesModule && test.evaluates !== false && !line.evaluated.length) throw new Error(test.name + ' names a module of the corpus, and none was evaluated.');
  if (running && !line.providerIds.length) throw new Error(test.name + ' shows no provider at all.');
}

async function inTurns(items, count, act) {
  const results = new Array(items.length);
  let next = 0;
  async function worker() {
    while (next < items.length) {
      const index = next++;
      results[index] = await act(items[index], index);
    }
  }
  await Promise.all(Array.from({ length: count }, worker));
  return results;
}

/** Writes `loading.jsonl`, one line per case, in the order of the list. Returns the count. */
export async function loadingFiles(tools, { only } = {}) {
  const oldCode = tools.oldPath('.');
  const marked = marker(oldCode);
  const [first, ...rest] = casesOf(oldCode).filter((test) => !only || only.includes(test.name));
  const baseline = await recordCase(oldCode, marked, first);
  if (baseline.exit !== 'running') throw new Error('The old API did not start without modules: ' + JSON.stringify(baseline));
  const others = await inTurns(rest, 4, (test) => recordCase(oldCode, marked, test, baseline.providerIds));
  const lines = [baseline, ...others];
  const tests = [first, ...rest];
  lines.forEach((line, index) => provePart(tests[index], line));
  tools.file('loading.jsonl', lines.map((line) => JSON.stringify(line)).join('\n') + '\n');
  return { loading: lines.length };
}
