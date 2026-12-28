// SPDX-License-Identifier: Apache-2.0
// What the old submissions code answers, one file per old function, for the Rust lane of spec 029 to be held to. Each
// file first carries the questions the old tests asked, with the name of the test, then made-up questions over the 98
// shipped playbooks and twelve shapes of a product. The helpers and the made-up data are in `tests/record/submissions`.
import { readFile } from 'node:fs/promises';
import { pathToFileURL } from 'node:url';
import { caseBook } from '../../record/submissions/book.mjs';
import { engineFile, moments, prepareCases, prepareInput, prepareRunner, shapes } from '../../record/submissions/engine.mjs';
import * as handoffs from '../../record/submissions/handoff.mjs';
import * as edges from '../../record/submissions/engine-edges.mjs';
import { insertions, lists, products, repairs } from '../../record/submissions/lists.mjs';
import { recordOldTest, schemaAnswer } from '../../record/submissions/old-tests.mjs';
import * as checks from '../../record/submissions/checks.mjs';
import * as press from '../../record/submissions/press.mjs';
import * as ranking from '../../record/submissions/ranking.mjs';
import * as web from '../../record/submissions/web.mjs';
import { oldService, standInDatabase, withService } from '../../record/submissions/services.mjs';

const engineSources = {
  'prepare.ts': ['prepareSubmission', 'changeHash', 'stableJson'],
  'markdown.ts': ['insertEntry', 'listSections', 'findExisting', 'normalizeHeading'],
  'render.ts': ['render', 'entryValues', 'entryPath', 'githubRepository', 'searchAddress', 'searchMatch', 'slugify', 'usedFields'],
  'eligibility.ts': ['checkEligibility'],
  'catalog.ts': ['loadDestinations', 'isStale', 'effectiveAutomation'],
  'schema.ts': ['playbookSchema'],
  'mcp-registry.ts': ['mcpServerName', 'mcpListingUrl', 'mcpRegistryChange'],
  'summary.ts': ['summaryMaxLength', 'entryWithSummary', 'takesListLine', 'takesRegistryDescription'],
};

// The old tests that ask functions directly. The other old tests of submissions go through the API and are recorded by
// `tests/record/api` into `tests/golden/api`.
const oldTests = ['packages/destinations/test/engine.test.mjs', 'apps/api/test/submission-handoff.test.mjs',
  'apps/api/test/submission-tracking.test.mjs', 'apps/api/test/list-links.test.mjs', 'apps/api/test/github-send.test.mjs',
  'apps/api/test/press-release-rules.test.mjs', 'apps/api/test/submission-report.test.mjs',
  'apps/api/test/listing-badge-image.test.mjs', 'apps/api/test/submission-digest.test.mjs', 'apps/web/tests/press-releases.test.mjs',
  'apps/web/tests/submissions.test.mjs', 'apps/web/tests/submission-sending.test.mjs', 'apps/web/tests/export.test.mjs'];
// Of a test file shared with other specs, only the calls of these functions belong to submissions.
const sharedTests = { 'apps/web/tests/export.test.mjs': ['submissionReportCsv'] };

const kebab = (name) => name.replace(/[A-Z]/g, (letter) => '-' + letter.toLowerCase());

function sourceOf(module, name) {
  if (module === engineFile || module === 'packages/destinations/dist/mcp-registry.js') {
    const [file] = Object.entries(engineSources).find(([, names]) => names.includes(name)) ?? ['index.ts'];
    return 'packages/destinations/src/' + file;
  }
  return module.replace('/dist/', '/src/').replace(/\.js$/, '.ts');
}

// Old functions whose name another file of this folder already has.
const renamed = { 'apps/api/dist/list-links.js:linkedLists': 'list-links' };

function fileOf(module, name) {
  const other = renamed[module + ':' + name];
  if (other) return other;
  if (module.startsWith('apps/web/')) return 'web-' + kebab(name);
  return kebab(name);
}

async function carryOldTests(oldPath, book) {
  for (const testFile of oldTests) {
    const only = sharedTests[testFile];
    for (const { name, calls } of await recordOldTest(oldPath(''), testFile)) {
      const ours = calls.filter((call) => !only || only.includes(call.function));
      for (const { module, function: called, input, output, error, status } of ours) {
        book.add(fileOf(module, called), sourceOf(module, called), { test: testFile + ': ' + name, input, output, error, status });
      }
    }
  }
}

// A read meant to show rows that shows none proves nothing, so it stops the generator. `empty` names the cases that are
// about showing nothing, and `alsoEmpty` picks more of them by their input. Refusals are left to their own files.
function assertShows(book, name, rowsOf, empty, alsoEmpty = () => false) {
  for (const item of book.outputs(name)) {
    if (item.error !== undefined) continue;
    if (empty.includes(item.note) || alsoEmpty(item)) continue;
    const rows = rowsOf(item.output);
    if (!Array.isArray(rows) || !rows.length) throw new Error(name + ' shows no rows for ' + (item.note ?? JSON.stringify(item.input)));
  }
}

function assertCovered(found, wanted, what) {
  const missing = wanted.filter((item) => !found.has(item));
  if (missing.length) throw new Error('No case shows ' + what + ': ' + missing.join(', '));
}

async function prepared(engine, catalog, book) {
  const run = prepareRunner(engine, catalog);
  const from = sourceOf(engineFile, 'prepareSubmission');
  for (const { note, input } of prepareCases(catalog, engine)) await book.run('prepare-catalog', from, run, input, { note });
  const list = catalog.find((playbook) => playbook.id === 'github:punkpeye/awesome-mcp-servers');
  const index = catalog.indexOf(list);
  const maximum = engine.summaryMaxLength(list);
  const summaries = [['é', maximum], ['é', maximum + 1], ['😀', maximum / 2], ['😀', maximum / 2 + 1]];
  for (const [sign, count] of summaries) {
    const shape = { ...shapes[0], profile: { ...shapes[0].profile, summary: sign.repeat(count) } };
    const note = list.id + ', a summary of ' + count + ' signs of ' + new TextEncoder().encode(sign).length + ' bytes';
    await book.run('prepare-catalog', from, run, [prepareInput(list, shape, moments.fresh, index, engine)], { note });
  }
  const values = engine.entryValues(shapes[0].profile, 'Databases');
  const longest = engine.render(list.entry.template, { ...values, summary: '' }).length + maximum;
  for (const count of [longest, longest + 1]) {
    const input = { ...prepareInput(list, shapes[0], moments.fresh, index, engine), entry: 'é'.repeat(count) };
    await book.run('prepare-catalog', from, run, [input], { note: list.id + ', an entry of ' + count + ' letters of two bytes' });
  }
  const answers = [...book.outputs('prepare-submission'), ...book.outputs('prepare-catalog')];
  const codes = new Set(answers.flatMap((item) => item.output?.problems ?? []).map((item) => item.code));
  assertCovered(codes, ['closed', 'not-accepted', 'ineligible', 'duplicate', 'section-required', 'entry-too-long', 'missing-field',
    'file-unavailable', 'invalid-path', 'invalid-entry'], 'the problem');
}

async function placed(engine, book) {
  const from = sourceOf(engineFile, 'insertEntry');
  for (const list of lists) {
    const note = list.name;
    const { output: sections } = await book.run('list-sections', from, engine.listSections, [list.text], { note });
    for (const input of insertions(list, sections)) await book.run('insert-entry', from, engine.insertEntry, input, { note });
    for (const product of products) await book.run('find-existing', from, engine.findExisting, [list.text, product], { note });
  }
  if (lists.length !== 30) throw new Error('There are ' + lists.length + ' made-up lists, not 30.');
  const found = book.outputs('find-existing').filter((item) => item.note === 'the product is there in several forms');
  if (!found.some((item) => item.output.length)) throw new Error('No made-up list shows a line that names the product.');
  for (const { note, input } of repairs.existing) await book.run('find-existing-repaired', from, engine.findExisting, input, { note });
  for (const { note, input } of repairs.endings) await book.run('insert-entry-repaired', from, engine.insertEntry, input, { note });
}

// `usedFields` is not exported by the package, so it is read from its own module.
async function engineEdges(engine, book, { usedFields }) {
  const source = (name) => sourceOf(engineFile, name);
  const parse = (value) => schemaAnswer(engine.playbookSchema.safeParse(value));
  for (const [note, playbook] of edges.playbooks) await book.run('playbook-schema', source('playbookSchema'), parse, [playbook], { note });
  const load = (catalogue) => edges.loadCatalogue(engine, catalogue);
  for (const { note, ...catalogue } of edges.catalogues) {
    const { output, error } = await load(catalogue);
    book.add('load-catalogue', source('loadDestinations'), { note, input: [catalogue], output, error });
  }
  for (const [playbook, now] of edges.staleness) {
    const parsed = engine.playbookSchema.parse(playbook);
    await book.run('is-stale', source('isStale'), (item, at) => engine.isStale(item, new Date(at)), [parsed, now]);
    await book.run('effective-automation', source('effectiveAutomation'), (item, at) => engine.effectiveAutomation(item, new Date(at)), [parsed, now]);
  }
  for (const template of [...edges.templates, ...edges.paths]) await book.run('used-fields', source('usedFields'), usedFields, [template]);
  for (const value of edges.slugs) await book.run('slugify', source('slugify'), engine.slugify, [value]);
  for (const url of edges.repositories) await book.run('github-repository', source('githubRepository'), engine.githubRepository, [url]);
  for (const profile of edges.profiles) {
    for (const category of edges.categories) {
      const { output: values } = await book.run('entry-values', source('entryValues'), engine.entryValues, [profile, category]);
      for (const template of edges.paths) await book.run('entry-path', source('entryPath'), engine.entryPath, [template, values]);
    }
    const values = engine.entryValues(profile, 'Developer Tools');
    for (const template of edges.templates) await book.run('render', source('render'), engine.render, [template, values]);
    await book.run('search-address', source('searchAddress'), engine.searchAddress, ['https://directory.example.com/search?q={{name|url}}&r={{repositoryUrl|url}}', profile]);
    await book.run('search-match', source('searchMatch'), engine.searchMatch, ['href="/servers/{{fullName}}"', profile]);
    await book.run('search-match', source('searchMatch'), engine.searchMatch, ['{{websiteUrl}}', profile]);
  }
  const form = edges.playbooks.find(([note]) => note === 'a form')[1];
  for (const rules of edges.eligibilityRules) {
    const playbook = engine.playbookSchema.parse({ ...form, eligibility: rules });
    for (const facts of edges.factSources) {
      const check = (item, source, at) => engine.checkEligibility(item, source, new Date(at));
      await book.run('check-eligibility', source('checkEligibility'), check, [playbook, facts, edges.eligibilityMoment]);
    }
  }
}

// The change of every shipped playbook for two products, with its steps and its link by hand, and for five playbooks of
// each way of sending, every address it may get.
async function handedOver(old, engine, catalog, book) {
  const handoff = await old(handoffs.handoffFile);
  const from = sourceOf(handoffs.handoffFile);
  const run = prepareRunner(engine, catalog);
  const receipts = [];
  const asked = new Map();
  for (const [index, playbook] of catalog.entries()) {
    for (const shape of [shapes[0], shapes[7]]) {
      const { change } = run(prepareInput(playbook, shape, moments.fresh, index, engine));
      const note = playbook.id + ', ' + shape.shape;
      await book.run('manual-link', from, handoff.manualLink, [change], { note });
      await book.run('agent-steps', from, handoff.agentSteps, [change], { note });
      const seen = asked.get(change.method) ?? 0;
      if (shape !== shapes[0] || seen === 5) continue;
      asked.set(change.method, seen + 1);
      const sites = [playbook.url];
      if (change.method === 'web-form') sites.push(null);
      for (const site of sites) {
        for (const url of handoffs.addressesFor(change, playbook.url)) {
          const { output } = await book.run('receipt-for', from, handoff.receiptFor, [change, url, site], { note });
          if (output && typeof output === 'object') receipts.push(output);
          if (change.method === 'web-form' && site) await book.run('on-site', from, handoff.onSite, [url, site], { note });
        }
      }
    }
  }
  const long = run(prepareInput(catalog.find((item) => item.target?.layout === 'file-per-entry'), shapes[0], moments.fresh, 0, engine)).change;
  for (const size of [7000, 7600, 7700, 8000, 9000]) {
    const change = { ...long, content: 'x'.repeat(size) };
    await book.run('manual-link', from, handoff.manualLink, [change], { note: 'a new file of ' + size + ' characters' });
  }
  const kinds = new Map();
  for (const receipt of receipts) kinds.set(receipt.kind, [...(kinds.get(receipt.kind) ?? []), receipt].slice(0, 6));
  for (const pair of handoffs.receiptPairs([...kinds.values()].flat())) await book.run('same-receipt', from, handoff.sameReceipt, pair);
}

async function threadEnds(old, seeded, book) {
  const { threadOutcome } = await old(handoffs.trackingFile);
  const from = sourceOf(handoffs.trackingFile);
  const seededThreads = handoffs.seededThreads(seeded, 150).map((thread, index) => ['seeded thread ' + (index + 1), thread]);
  for (const [note, thread] of [...handoffs.threads, ...seededThreads]) {
    for (const kind of ['pull-request', 'issue']) await book.run('thread-outcome', from, threadOutcome, [kind, thread], { note });
  }
  const states = new Set(book.outputs('thread-outcome').map((item) => item.output.state + ' ' + item.output.reason));
  assertCovered(states, ['sent null', 'needs_you changes-requested', 'needs_you comment', 'accepted merged', 'accepted completed',
    'declined closed'], 'the end of a thread');
}

// The file the registry gets, and the limits each shipped playbook gives a written summary.
async function registryFiles(old, engine, catalog, book) {
  const registry = await old(handoffs.registryFile);
  const from = sourceOf(handoffs.registryFile, 'mcpRegistryChange');
  const change = (profile, entry, exists) => {
    const problems = [];
    const fields = registry.mcpRegistryChange(profile, entry, exists, problems);
    return { change: fields, problems };
  };
  for (const profile of handoffs.registryProfiles) {
    for (const entry of handoffs.registryEntries) {
      for (const exists of [false, true]) await book.run('mcp-registry-change', from, change, [profile, entry, exists]);
    }
  }
  for (const url of edges.repositories) await book.run('mcp-server-name', from, registry.mcpServerName, [url]);
  for (const name of ['io.github.example-org/pg-bridge', 'io.github.Example-Org/Pg.Bridge', 'io.example/server name?#', '数据/桥']) {
    await book.run('mcp-listing-url', from, registry.mcpListingUrl, [name]);
  }
  const byId = new Map(catalog.map((playbook) => [playbook.id, playbook]));
  const limits = (id, profile, summary, section) => {
    const playbook = byId.get(id);
    return { summaryMaxLength: engine.summaryMaxLength(playbook), entryWithSummary: engine.entryWithSummary(playbook, profile, summary, section),
      takesListLine: engine.takesListLine(playbook), takesRegistryDescription: engine.takesRegistryDescription(playbook) };
  };
  const summaryFrom = 'packages/destinations/src/summary.ts';
  for (const playbook of catalog) {
    for (const section of ['Databases', null]) {
      await book.run('summary-limits', summaryFrom, limits, [playbook.id, shapes[0].profile, 'Own words, "quoted" & short.', section]);
    }
  }
}

// A destinations service over the shipped catalogue and the made-up playbooks, whose database answers with `answers`.
function destinationsOf(modules, catalog, answers, domain = 'pg-bridge.example.com') {
  const db = standInDatabase({ answers });
  const research = { project: async (tenant, projectId) => ({ id: projectId, tenantId: tenant, domain }) };
  const profiles = Object.assign(Object.create(modules.profiles.ProductProfilesService.prototype), { storage: { db: db.db }, research });
  const service = Object.assign(Object.create(modules.destinations.DestinationsService.prototype), { catalog, storage: { db: db.db },
    profiles, research });
  return { service, db };
}

const reasonsWanted = [/^Covers /, /^Merged [1-9]\d* outside/, /^Merged no outside/, / once in the last /, / times in the last /,
  /within the day /, /within one day /, /within \d+ days /, /^Pinler prepares the entry and your agent/, /^Pinler can send/,
  /^Pinler prepares the entry and you send/, /^Your product meets/, /^Needs a /];

async function ranked(oldPath, engine, catalog, book, during) {
  const modules = { destinations: await oldService(oldPath(ranking.destinationsFile)),
    profiles: await oldService(oldPath('apps/api/dist/product-profiles.service.js')) };
  const { closedSubmissionStates } = await import(pathToFileURL(oldPath('apps/api/dist/schema.js')).href);
  const extra = ranking.extraPlaybooks.map((playbook) => engine.playbookSchema.parse(playbook));
  const all = [...catalog, ...extra];
  const from = sourceOf(ranking.destinationsFile);
  const openOf = (rows) => rows.filter((row) => !closedSubmissionStates.includes(row.state));
  const rank = (profile, situation, goal, moment, page) => during({ moment }, () => withService(situation, async (asked) => {
    const { service, db } = destinationsOf(modules, all, [profile ? [profile] : [], openOf(situation.open)]);
    const answer = await service.recommend('tenant-1', 'project-1', page, goal);
    return { answer, asked, unanswered: db.unanswered() };
  }));
  const page = { offset: 0, limit: 200 };
  const [first, measured] = [ranking.situations[0], ranking.situations[1]];
  const asks = [];
  for (const [name, profile, once] of ranking.profiles) {
    if (once) {
      asks.push([name + ', ' + first.name, profile, first, 'fit', ranking.rankingMoments[0], page]);
      continue;
    }
    for (const situation of ranking.situations) asks.push([name + ', ' + situation.name, profile, situation, 'fit', ranking.rankingMoments[0], page]);
    for (const goal of ['authority', 'reach']) asks.push([name + ', ' + measured.name, profile, measured, goal, ranking.rankingMoments[0], page]);
  }
  const [name, profile] = ranking.profiles[0];
  for (const moment of ranking.rankingMoments.slice(1)) {
    for (const goal of ranking.goals) asks.push([name + ', ' + measured.name + ', later', profile, measured, goal, moment, page]);
  }
  for (const part of [{ offset: 0, limit: 5 }, { offset: 30, limit: 10 }, { offset: 500, limit: 10 }]) {
    asks.push([name + ', one page', profile, first, 'fit', ranking.rankingMoments[0], part]);
  }
  asks.push(['no profile yet', null, first, 'fit', ranking.rankingMoments[0], page]);
  for (const [note, ...input] of asks) await book.run('recommend', from, rank, input, { note });
  const takesNothing = (item) => item.note.startsWith('a kind no destination takes') || item.input[4].offset >= 500;
  assertShows(book, 'recommend', (output) => output?.answer, ['no profile yet'], takesNothing);
  const reasons = new Set(book.outputs('recommend').flatMap((item) => item.output?.answer ?? []).flatMap((item) => item.reasons));
  const missing = reasonsWanted.filter((pattern) => ![...reasons].some((reason) => pattern.test(reason)));
  if (missing.length) throw new Error('No ranking gives a reason like ' + missing.join(', '));

  const replace = (rows, submissionId) => during({ moment: ranking.rankingMoments[0] }, () => withService(measured, async () => {
    const { service } = destinationsOf(modules, all, [[profile], openOf(rows), rows]);
    return service.replacements('tenant-1', 'project-1', submissionId);
  }));
  for (const { note, id, rows } of ranking.replacementCases) await book.run('replacements', from, replace, [rows, id], { note });
  assertShows(book, 'replacements', (output) => output, []);

  // The profile row is null when the project has none yet.
  const candidates = (domain, row, cited, part) => withService({ cited }, async () => {
    const { service } = destinationsOf(modules, all, [row ? [row] : []], domain);
    return service.candidates('tenant-1', 'project-1', part);
  });
  for (const { note, domain, website, profile: has = true, cited, page: part } of ranking.candidateCases) {
    const row = has ? { ...ranking.candidateProfile, websiteUrl: website } : null;
    await book.run('candidates', from, candidates, [domain, row, cited, part], { note });
  }
  assertShows(book, 'candidates', (output) => output, []);
  const linked = (row, rows, part) => withService({}, async () => {
    const { service } = destinationsOf(modules, all, [row ? [row] : [], rows]);
    return service.linkedLists('tenant-1', 'project-1', part);
  });
  for (const { note, repositoryUrl, profile: has = true, rows, page: part } of ranking.linkedListCases) {
    const row = has ? { ...ranking.candidateProfile, repositoryUrl } : null;
    await book.run('linked-lists', from, linked, [row, rows, part], { note });
  }
  assertShows(book, 'linked-lists', (output) => output, []);
  await book.run('goal-from', from, modules.destinations.goalFrom, [undefined], { note: 'no goal given' });
  for (const value of ['fit', 'authority', 'reach', 'Fit', '', 'popularity']) {
    await book.run('goal-from', from, modules.destinations.goalFrom, [value]);
  }
  const { service } = destinationsOf(modules, catalog, []);
  const at = (act) => during({ moment: ranking.rankingMoments[0] }, act);
  for (const input of ranking.searches) await book.run('search-destinations', from, (...values) => at(() => service.search(...values)), input);
  for (const id of ['directory:glama', 'registry:modelcontextprotocol', 'directory:unknown']) {
    await book.run('read-destination', from, (value) => at(() => service.read(value)), [id]);
  }
}

// A submissions service whose database answers by table. The destinations and profiles are the old services too.
async function submissionsOf(oldPath, catalog) {
  const modules = { submissions: await oldService(oldPath(checks.submissionsFile)), destinations: await oldService(oldPath(ranking.destinationsFile)),
    profiles: await oldService(oldPath('apps/api/dist/product-profiles.service.js')),
    registry: await import(pathToFileURL(oldPath(checks.registryReaderFile)).href) };
  return ({ tables, row, outside = {} }) => {
    const db = standInDatabase({ tables, row });
    const storage = { db: db.db };
    const research = { project: async (tenant, projectId) => ({ id: projectId, tenantId: tenant, domain: 'pg-bridge.example.com' }) };
    const profiles = Object.assign(Object.create(modules.profiles.ProductProfilesService.prototype), { storage, research });
    const destinations = Object.assign(Object.create(modules.destinations.DestinationsService.prototype), { catalog, storage, profiles, research });
    const service = Object.assign(Object.create(modules.submissions.SubmissionsService.prototype), { storage, profiles, destinations,
      registry: new modules.registry.RegistryReader(), ...outside });
    return { service, db };
  };
}

async function checked(oldPath, catalog, book, during) {
  const make = await submissionsOf(oldPath, catalog);
  const from = sourceOf(checks.submissionsFile);
  const moment = '2026-12-15T09:00:00.000Z';
  const profileRow = [checks.checkProfile];
  const check = (row, situation) => during({ moment, pages: situation.pages }, () => withService({}, async (asked) => {
    const events = situation.lastEvent === undefined ? [] : [situation.lastEvent ? [situation.lastEvent] : []];
    const outside = {
      github: { thread: async (repository, kind, number) => {
        asked.push({ thread: { repository, kind, number } });
        return situation.thread;
      } },
      listings: { page: async (url, site, terms, addresses) => {
        asked.push({ page: { url, site, terms, addresses } });
        return situation.page;
      } },
    };
    const tables = { product_profiles: [profileRow, profileRow], submissions: [[row]], submission_events: events };
    const { service, db } = make({ tables, row: situation.lost ? null : row, outside });
    const answer = await service.check('tenant-1', 'project-1', row.id);
    return { answer, writes: db.writes, asked };
  }));
  const saved = process.env.PINLER_MCP_REGISTRY_URL;
  try {
    for (const { note, row, ...situation } of checks.threadChecks) await book.run('check-thread', from, check, [row, situation], { note });
    for (const { note, row, ...situation } of checks.pageChecks) await book.run('check-listing-page', from, check, [row, situation], { note });
    for (const { note, row, registryUrl, ...situation } of checks.registryChecks) {
      delete process.env.PINLER_MCP_REGISTRY_URL;
      if (registryUrl) process.env.PINLER_MCP_REGISTRY_URL = registryUrl;
      await book.run('check-registry', from, (...input) => check(...input), [row, situation, registryUrl ?? null], { note });
    }
  } finally {
    if (saved === undefined) delete process.env.PINLER_MCP_REGISTRY_URL;
    else process.env.PINLER_MCP_REGISTRY_URL = saved;
  }
  for (const name of ['check-thread', 'check-listing-page', 'check-registry']) assertShows(book, name, (output) => output?.writes, []);
  const states = new Set(['check-thread', 'check-listing-page', 'check-registry'].flatMap((name) => book.outputs(name))
    .map((item) => item.output?.answer?.state));
  assertCovered(states, ['sent', 'needs_you', 'accepted', 'declined', 'listed', 'removed'], 'the state after a check');

  const suggest = (row, answers) => during({ moment }, () => withService(answers, async (asked) => {
    const tables = { product_profiles: [profileRow, profileRow, profileRow], submissions: [[row]] };
    const connections = { writerContext: async (tenant, writerId) => ({ tenantId: tenant, accountId: 'account-of-' + writerId }) };
    const { service } = make({ tables, row, outside: { connections } });
    const answer = await service.suggestSummary('tenant-1', 'project-1', row.id, 'writer-1');
    return { answer, asked };
  }));
  for (const { note, destinationId, state = 'draft', section = 'Databases', answers } of checks.summaryChecks) {
    const row = checks.sentRow({ destinationId, state, section, receipt: null, approvedHash: null, approvedAt: null });
    await book.run('suggest-summary', from, suggest, [row, answers], { note });
  }
}

const pressChecks = ['missing-headline', 'long-headline', 'missing-dateline', 'missing-body', 'quote-in-body', 'body-length',
  'quote-without-speaker', 'quote-not-confirmed', 'missing-about', 'missing-contact', 'missing-evidence', 'unsupported-claim'];

async function pressReleases(old, book) {
  const rules = await old(press.pressFile);
  const from = sourceOf(press.pressFile);
  for (const [note, content] of press.releases) {
    await book.run('press-release-checks', from, rules.pressReleaseChecks, [content], { note });
    await book.run('press-release-hash', from, rules.pressReleaseHash, [content], { note });
  }
  const codes = new Set(book.outputs('press-release-checks').flatMap((item) => item.output).map((check) => check.code));
  assertCovered(codes, pressChecks, 'the press check');
  const everything = press.releases.find(([note]) => note === 'everything missing')[1];
  await book.run('blocking-press-release-checks', from, rules.blockingPressReleaseChecks, [rules.pressReleaseChecks(everything)]);
  for (const [note, content] of press.exports) {
    await book.run('press-release-text', from, rules.pressReleaseText, [content], { note });
    await book.run('press-release-markdown', from, rules.pressReleaseMarkdown, [content], { note });
    await book.run('press-release-html', from, rules.pressReleaseHtml, [content], { note });
    await book.run('press-release-hash', from, rules.pressReleaseHash, [content], { note });
  }
  for (const items of press.quoteInputs) await book.run('press-quotes', from, rules.pressQuotes, [items]);
  const web = await old(press.webPressFile);
  const webFrom = press.webPressFile;
  for (const [note, content] of press.exports) {
    for (const [format] of web.pressFormats) await book.run('web-press-file', webFrom, web.pressFile, [content, format], { note });
    await book.run('web-body-words', webFrom, web.bodyWords, [content.body], { note });
    await book.run('web-press-name', webFrom, web.pressName, [content], { note });
  }
  for (const headline of ['', '---', 'A'.repeat(80) + ' tail', 'Éclair: 2.0!']) {
    await book.run('web-press-file', webFrom, web.pressFile, [{ headline }, 'markdown']);
    await book.run('web-press-name', webFrom, web.pressName, [{ headline }]);
  }
  for (const body of ['', 'one', ' one\ttwo\n']) await book.run('web-body-words', webFrom, web.bodyWords, [body]);
  for (const value of ['launch', 'funding', 'Launch', '', 'unknown']) await book.run('web-kind-of', webFrom, web.kindOf, [value]);
  for (const value of ['text', 'html', 'markdown', 'pdf', '']) await book.run('web-format-of', webFrom, web.formatOf, [value]);
  for (const [note, content] of press.releases.slice(0, 4)) {
    const checks = rules.pressReleaseChecks(content);
    for (const unsaved of [false, true]) await book.run('web-press-approve-hint', webFrom, web.pressApproveHint, [{ checks }, unsaved], { note });
  }
}

async function reports(old, book) {
  const report = await old(press.reportFile);
  const from = sourceOf(press.reportFile);
  const dated = (events) => events.map((event) => ({ ...event, createdAt: new Date(event.createdAt) }));
  const entryOf = (entry) => ({ ...entry, createdAt: new Date(entry.createdAt), lastCheckedAt: entry.lastCheckedAt && new Date(entry.lastCheckedAt) });
  const rows = [];
  for (const { note, entry, destination, events } of press.reportEntries) {
    await book.run('timeline', from, (state, list) => report.timeline(state, dated(list)), [entry.state, events], { note });
    await book.run('listing-facts', from, (state, list) => report.listingFacts(state, dated(list)), [entry.state, events], { note });
    const row = (item, list, site) => report.reportRow(entryOf(item), dated(list), site);
    const { output } = await book.run('report-row', from, row, [entry, events, destination], { note });
    rows.push(JSON.parse(JSON.stringify(output)));
  }
  const csv = await old(press.csvFile);
  await book.run('web-submission-report-csv', press.csvFile, csv.submissionReportCsv, [rows], { note: 'the report rows above' });
  await book.run('web-submission-report-csv', press.csvFile, csv.submissionReportCsv, [[]], { note: 'no entries' });
  for (const line of press.csvLines) await book.run('web-submission-report-csv', press.csvFile, csv.submissionReportCsv, [[line]]);
  const badge = await old(press.badgeFile);
  for (const count of press.badgeCounts) {
    await book.run('listing-badge-value', sourceOf(press.badgeFile), badge.listingBadgeValue, [count]);
    await book.run('listing-badge-image', sourceOf(press.badgeFile), badge.listingBadgeImage, [count]);
  }
}

// The helpers no old test calls. `displayDate` is left out: it writes the date in the reader's own locale and zone.
async function webHelpers(old, book) {
  const lib = await old(web.webSubmissionsFile);
  const from = web.webSubmissionsFile;
  for (const figures of web.siteFigures) await book.run('web-has-reading', from, lib.hasReading, [figures]);
  for (const destination of web.destinations) await book.run('web-route-label', from, lib.routeLabel, [destination]);
  for (const line of web.ruleLines) await book.run('web-rules-link', from, lib.rulesLink, [line]);
  for (const id of web.badgeIds) await book.run('web-listing-badge-image-path', from, lib.listingBadgeImagePath, [id]);
  for (const state of web.states) await book.run('web-state-label', from, lib.stateLabel, [state]);
  for (const method of web.methods) await book.run('web-address-label', from, lib.addressLabel, [method]);
  for (const receipt of web.receipts) await book.run('web-follows-thread', from, lib.followsThread, [receipt]);
  for (const events of web.eventLists) {
    await book.run('web-latest-check', from, lib.latestCheck, [events]);
    await book.run('web-sent-at', from, lib.sentAt, [{ events, updatedAt: '2026-12-15T09:00:00.000Z' }]);
  }
}

export default async function generate({ old, oldPath, file, seeded, during }) {
  const book = caseBook();
  const engine = await old(engineFile);
  const catalog = engine.loadDestinations('');
  if (catalog.length !== 98) throw new Error('The old catalogue holds ' + catalog.length + ' playbooks, not 98.');
  await carryOldTests(oldPath, book);
  await prepared(engine, catalog, book);
  await placed(engine, book);
  await engineEdges(engine, book, await old('packages/destinations/dist/render.js'));
  await handedOver(old, engine, catalog, book);
  await threadEnds(old, seeded, book);
  await registryFiles(old, engine, catalog, book);
  await ranked(oldPath, engine, catalog, book, during);
  await checked(oldPath, catalog, book, during);
  await pressReleases(old, book);
  await reports(old, book);
  await webHelpers(old, book);
  book.write(file);
  file('README.md', await readFile(new URL('../../record/submissions/README.md', import.meta.url), 'utf8'));
}
