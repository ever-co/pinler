// SPDX-License-Identifier: Apache-2.0
// Runs in a child process of `writing.mjs`. The built old API runs in this process, as the old tests of writing ran
// it, with the recording writer of the corpus named in PINLER_WRITER_MODULES. It goes through the four uses of a
// writing model and writes what the API answered and what the module received into RECORD_RESULT_FILE.
import { once } from 'node:events';
import { readFileSync, writeFileSync } from 'node:fs';
import { createServer } from 'node:http';
import { join } from 'node:path';
import { setTimeout as wait } from 'node:timers/promises';
import { pathToFileURL } from 'node:url';

const { RECORD_OLD_CODE: oldCode, RECORD_CASE_FOLDER: folder, RECORD_RESULT_FILE: resultFile } = process.env;
const keys = JSON.parse(process.env.PINLER_API_KEYS);
const writerId = 'acme-recorder';
const deadlineMark = Symbol.for('pinler.record.deadlineMs');

// The deadline each use gives its signal is written on the signal, so the module can say which one it got. Nothing
// else of the signals changes.
const realTimeout = AbortSignal.timeout;
const realAny = AbortSignal.any;
AbortSignal.timeout = (milliseconds) => {
  const signal = realTimeout.call(AbortSignal, milliseconds);
  signal[deadlineMark] = milliseconds;
  return signal;
};
AbortSignal.any = (signals) => {
  const signal = realAny.call(AbortSignal, signals);
  const deadlines = signals.map((each) => each[deadlineMark]).filter((value) => value !== undefined);
  if (deadlines.length) signal[deadlineMark] = Math.min(...deadlines);
  return signal;
};

const filler = (count) => Array.from({ length: count }, (_, index) => 'word' + index).join(' ');
const article = { title: 'How to keep a pottery class full', metaDescription: 'Why pottery students miss a class, and the '
  + 'reminder and deposit habits that bring the empty wheels back for a small studio.',
  markdown: 'A missed class leaves a wheel empty.\n\n## Reminders\n\n' + filler(320) };
const calculator = '<label>Clay in kilograms <input id="k" type="number" value="2"></label>'
  + '<button type="button" id="go">Work out the cost</button><p id="o" aria-live="polite"></p>'
  + '<script>go.onclick = () => { o.textContent = "Cost: " + Number(k.value) * 4; };</script>';
const tool = { title: 'Clay cost calculator', html: calculator, height: 260 };
const pitchBody = 'Hi Ada,\n\nYou wrote "We tried each wheel with a class of six" and Kilnwise was made for that class: '
  + 'https://kilnwise.example.com/\n\nWould you add it to the list?';
const pitch = { subject: 'One more wheel for your list', body: pitchBody };
const summary = { summary: 'Books pottery classes and fills empty wheels.' };
const reply = (fields, inputTokens, outputTokens) => ({ reply: { text: JSON.stringify(fields), model: 'acme-large-2',
  inputTokens, outputTokens } });
// One site per pitch, because a site with an open pitch takes no second one.
const studioPage = (site) => '<html lang="en"><head><title>The 7 best pottery booking apps</title>'
  + '<meta name="author" content="Ada Vance"></head><body><article><p>We tried each wheel with a class of six.</p>'
  + '<p>Tips? Write to <a href="mailto:editor@' + site + '">the editor</a>.</p></article></body></html>';

const oldFile = (path) => import(pathToFileURL(join(oldCode, path)).href);
const results = [];
let callsRead = 0;

function newCalls() {
  const lines = readFileSync(join(folder, 'writer-calls.jsonl'), { encoding: 'utf8', flag: 'a+' }).split('\n').filter(Boolean);
  const fresh = lines.slice(callsRead).map((line) => JSON.parse(line));
  callsRead = lines.length;
  return fresh;
}

function answers(list) {
  writeFileSync(join(folder, 'writer-answers.json'), JSON.stringify(list));
}

async function pageServer() {
  const server = createServer((request, response) => {
    const site = /^\/best-wheels\/([a-z0-9-]+\.example\.org)$/.exec(request.url)?.[1];
    if (!site) return response.writeHead(404).end();
    response.writeHead(200, { 'content-type': 'text/html' }).end(studioPage(site));
  });
  server.listen(0, '127.0.0.1');
  await once(server, 'listening');
  return server;
}

const pages = await pageServer();
process.env.PINLER_LISTING_FETCH_ORIGIN = 'http://127.0.0.1:' + pages.address().port;
const { createApp } = await oldFile('apps/api/dist/app.js');
const { ResearchDatabase } = await oldFile('apps/api/dist/database.js');
const { ConnectionsService } = await oldFile('apps/api/dist/connections.service.js');
const { mentionProspects } = await oldFile('apps/api/dist/schema.js');

async function started() {
  const app = await createApp();
  await app.listen(0, '127.0.0.1');
  const origin = await app.getUrl();
  async function request(method, path, body, tenant = 'acme-team') {
    const response = await fetch(origin + '/v1' + path, { method, body: body === undefined ? undefined : JSON.stringify(body),
      headers: { authorization: 'Bearer ' + keys[tenant], 'content-type': 'application/json' } });
    const text = await response.text();
    return { status: response.status, body: text ? JSON.parse(text) : null };
  }
  return { app, request };
}

let { app, request } = await started();

function record(name, fields) {
  results.push({ name, ...fields, calls: newCalls() });
}

async function until(read, done) {
  for (let attempt = 0; attempt < 1200; attempt += 1) {
    const current = await read();
    if (done(current)) return current;
    await wait(100);
  }
  throw new Error('A writing job did not end within two minutes.');
}

// The four uses, each made ready in the workspace `acme-team`, each with a fresh item per job.
const project = (await request('POST', '/projects', { name: 'Kilnwise', domain: 'kilnwise.example.com' })).body;
const projectPath = '/projects/' + project.id;
const content = projectPath + '/content';
await request('PUT', content + '/settings', { audience: 'Pottery studio owners', avoid: ['medical advice'],
  excludedCompetitors: ['Acme Kilns'] });
const profile = { name: 'Kilnwise', kind: 'saas', summary: 'Books pottery classes.',
  description: 'Online booking with reminders for pottery studios.', websiteUrl: 'https://kilnwise.example.com',
  pricing: 'paid', openSource: false, categories: ['booking'] };
await request('PUT', projectPath + '/profile', profile);

async function headline(text) {
  const added = await request('POST', content + '/headlines', { headlines: [{ headline: text, keyword: 'pottery classes' }] });
  return added.body.inserted[0].id;
}

let submission;
const uses = {
  async article() {
    const id = await headline('How to keep a pottery class full ' + results.length);
    const path = content + '/headlines/' + id;
    return {
      start: () => request('POST', path + '/write', { writerId }),
      job: () => until(() => request('GET', path + '/writing').then((answer) => answer.body),
        (job) => job.state === 'done' || job.state === 'failed'),
    };
  },
  async 'mini-tool'() {
    const id = await headline('What clay costs for a class ' + results.length);
    const created = (await request('POST', content + '/headlines/' + id + '/article',
      { metaDescription: article.metaDescription, markdown: article.markdown })).body;
    if (!created?.id) throw new Error('The article was not saved: ' + JSON.stringify(created));
    const path = content + '/articles/' + created.id;
    return {
      start: () => request('POST', path + '/tool/write', { writerId, description: 'A clay cost calculator for a class' }),
      job: () => until(() => request('GET', path).then((answer) => answer.body.toolWriting),
        (job) => job?.state === 'done' || job?.state === 'failed'),
    };
  },
  async pitch() {
    const db = app.get(ResearchDatabase).db;
    const site = 'crafts-' + results.length + '.example.org';
    const address = 'https://' + site + '/best-wheels/' + site;
    const [row] = await db.insert(mentionProspects).values({ projectId: project.id, address, host: new URL(address).hostname,
      title: 'The 7 best pottery booking apps', state: 'shortlisted',
      reasons: [{ kind: 'ranking-list', detail: 'Ranks 3 for "pottery booking app"', runId: null, observation: null }] })
      .returning();
    const prepared = (await request('POST', projectPath + '/pitches', { prospectId: row.id })).body;
    if (!prepared?.id) throw new Error('The pitch was not prepared: ' + JSON.stringify(prepared));
    const path = projectPath + '/pitches/' + prepared.id;
    return {
      start: () => request('POST', path + '/write', { writerId }),
      job: () => until(() => request('GET', path).then((answer) => answer.body),
        (current) => current.writing?.state === 'done' || current.writing?.state === 'failed'),
    };
  },
  // A destination takes one open submission per product, and a summary saves nothing, so every summary asks the same one.
  async 'submission summary'() {
    submission ??= (await request('POST', projectPath + '/submissions', { destinationId: 'directory:clay-finder' })).body;
    if (!submission?.id) throw new Error('The submission was not prepared: ' + JSON.stringify(submission));
    return { start: () => request('POST', projectPath + '/submissions/' + submission.id + '/summary-suggestion', { writerId }) };
  },
};
if (process.env.RECORD_ONLY_SETUP) {
  const profileAnswer = await request('GET', projectPath + '/profile');
  const tried = {};
  for (const use of Object.keys(uses)) tried[use] = await uses[use]().then(() => 'ready', (error) => error.message);
  writeFileSync(resultFile, JSON.stringify({ profileAnswer, tried }));
  await app.close();
  pages.close();
  process.exit(0);
}

const goodAnswers = { article: reply(article, 900, 1400), 'mini-tool': reply(tool, 700, 900), pitch: reply(pitch, 700, 120),
  'submission summary': reply(summary, 210, 30) };

async function runUse(use, name, answer) {
  const ready = await uses[use]();
  if (answer) answers([answer]);
  const started = await ready.start();
  const job = ready.job && started.status < 300 ? await ready.job() : undefined;
  record(name, { use, answer: answer ?? null, status: started.status, answered: started.body, ...(job && { job }) });
}

newCalls();
delete process.env.ACME_RECORDER_KEY;
record('the list of a team workspace that saved nothing, without the operator variable', { answered: (await request('GET', '/writers')).body });
for (const use of Object.keys(uses)) await runUse(use, use + ': refused without a key');

process.env.ACME_RECORDER_KEY = 'operator-variable-made-up';
record('the list of a team workspace that saved nothing, with the operator variable', { answered: (await request('GET', '/writers')).body });
await runUse('article', 'article: written with the operator variable, credentials absent', goodAnswers.article);

const saved = await request('PATCH', '/providers/' + writerId + '/settings',
  { credentials: { apiKey: 'workspace-key-made-up', model: 'acme-small' } });
record('a saved key', { status: saved.status, answered: saved.body });
record('the list after the key was saved', { answered: (await request('GET', '/writers')).body });
record('the list of another team workspace, still without a key of its own',
  { answered: (await request('GET', '/writers', undefined, 'acme-other')).body });

const failures = [
  ['a thrown sentence', { throw: 'Acme recorder is over its made-up limit: réessayez plus tard.' }],
  ['an Error without a message', { throwEmpty: true }],
  ['a thrown value that is no Error', { throwValue: 'made-up failure text' }],
];
for (const use of Object.keys(uses)) {
  await runUse(use, use + ': written with the saved key', goodAnswers[use]);
  for (const [name, answer] of failures) await runUse(use, use + ': ' + name, answer);
}

const connections = app.get(ConnectionsService);
const personal = 'user:acme-person';
const personalList = connections.writers(personal).then((list) => ({ answered: list }));
record('the list of a personal workspace that saved nothing, with the operator variable', await personalList);
const personalRefusal = await connections.writerContext(personal, writerId).then(() => null,
  (error) => ({ status: error.getStatus?.() ?? null, message: error.message }));
record('a personal workspace asks for a writing job without a key', { refused: personalRefusal });

await runUse('submission summary', 'submission summary: the model never answers, the deadline ends it', { waitForAbort: true });

// The worker's stop: the article job is running when the API shuts down, then the API starts again on the same data.
const held = await uses.article();
answers([{ waitForAbort: true }]);
const queued = await held.start();
await until(async () => newCallsPeek(), (calls) => calls.some((call) => call.call === 'complete'));
await app.close();
({ app, request } = await started());
const afterRestart = await held.job();
record('article: the API stops while the model writes', { use: 'article', answer: { waitForAbort: true },
  status: queued.status, answered: queued.body, job: afterRestart });

function newCallsPeek() {
  const lines = readFileSync(join(folder, 'writer-calls.jsonl'), 'utf8').split('\n').filter(Boolean);
  return lines.slice(callsRead).map((line) => JSON.parse(line));
}

await app.close();
pages.close();
writeFileSync(resultFile, JSON.stringify(results));
