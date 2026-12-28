// SPDX-License-Identifier: Apache-2.0
// T1005: the projects and stored answers behind the project report cases. Captures of the answer collector are made by
// the old provider (`runProvider('answer-evidence', 'answers', ...)`), as its worker would; rows of a recorded search
// surface are written by hand, like the old test does (`apps/api/test/project-reports.test.mjs:80-84`).
import { idFor } from '../audits/old-app.mjs';

const query = 'How do I choose a bicycle?';
const base = { prompt: query, engine: 'Recorded engine', answer: 'A captured answer.', comparisonDomains: 'rival.example',
  citations: ['https://shop.rival.example/guide', 'https://reference.example/info'] };

// A moment of the world: second `second` of 14 June 2026, with `micro` microseconds.
function at(second, micro = 0) {
  const seconds = String(second % 60).padStart(2, '0');
  const minutes = String(Math.floor(second / 60)).padStart(2, '0');
  return '2026-06-14T09:' + minutes + ':' + seconds + '.' + String(micro).padStart(6, '0') + 'Z';
}

function project(name, tenant, domain) {
  return { name, id: idFor('reports', 'project ' + name), tenant, title: name, domain, market: 'US', language: 'en' };
}

const projects = [
  project('observed gaps', 'alpha', 'example.org'), project('edges', 'alpha', 'edges.example'),
  project('keys', 'alpha', 'keys.example'), project('empty', 'alpha', 'empty.example'),
  project('foreign', 'beta', 'foreign.example'),
];

// The captures of the old test in its order (lines 69-77), then its two rows of a recorded surface (80-84).
function oldTestCaptures() {
  return [
    ['first', base], ['the same capture again', base], ['a second independent capture', { ...base, answer: 'Second independent capture.' }],
    ['another question', { ...base, prompt: 'What is a touring bicycle?' }],
    ['an owned citation', { ...base, citations: ['https://example.org/owned', 'https://rival.example/guide'] }],
    ['only another source', { ...base, citations: ['https://reference.example/info'] }], ['no citation', { ...base, citations: [] }],
    ['no list of citations', { ...base, citations: undefined }],
    ['an invalid citation', { ...base, citations: ['https://rival.example/guide', 'invalid'], engine: 'Second engine' }],
  ].map(([name, input], index) => ({ name: 'old test: ' + name, project: 'observed gaps', input: JSON.parse(JSON.stringify(input)),
    createdAt: at(index + 1, 100_001) }));
}

// Captures of the edges project: one group of five samples with ties, a second engine of the same question, the order
// of questions in bytes, and both buckets of the source availability definition.
function edgeCaptures() {
  const tent = 'Which tent is lightest?';
  const competing = { prompt: tent, engine: 'Engine A', comparisonDomains: 'rival.example', citations: ['https://shop.rival.example/a'] };
  const captures = [
    ['tent: whole second', { ...competing, answer: 'Answer one.' }, at(10, 0)],
    ['tent: one tenth', { ...competing, answer: 'Answer two.' }, at(10, 100_000)],
    ['tent: tie in one microsecond, first id', { ...competing, answer: 'Answer three.' }, at(10, 123_456)],
    ['tent: tie in one microsecond, second id', { ...competing, answer: 'Answer four.' }, at(10, 123_456)],
    ['tent: one microsecond later in the same millisecond', { ...competing, answer: 'Answer five.' }, at(10, 123_457)],
    ['tent: twelve hundredths', { ...competing, answer: 'Answer six.' }, at(10, 120_000)],
    ['tent: second engine', { ...competing, engine: 'Engine B', answer: 'Answer seven.' }, at(11, 1)],
    ['tent: second engine again', { ...competing, engine: 'Engine B', answer: 'Answer eight.' }, at(12, 0)],
    ['order: a capital first', { ...competing, prompt: 'Banana?', answer: 'Yellow.' }, at(13, 0)],
    ['order: a small letter', { ...competing, prompt: 'apple?', answer: 'Red.' }, at(13, 1)],
    ['order: an accented letter', { ...competing, prompt: 'éclair?', answer: 'Sweet.' }, at(13, 2)],
    ['order: a letter of another script', { ...competing, prompt: 'باب?', answer: 'Door.' }, at(13, 3)],
    ['partial: an invalid source', { ...competing, prompt: 'Is the list partial?', citations: ['https://shop.rival.example/a', 'invalid'],
      answer: 'Partly.' }, at(14, 0)],
    ['missing: no list of sources', { prompt: 'Is the list missing?', engine: 'Engine A', answer: 'No list.' }, at(15, 0)],
  ];
  return captures.map(([name, input, createdAt]) => ({ name: 'edges: ' + name, project: 'edges', input, createdAt }));
}

// One row of a recorded search surface: an answer to `prompt` from `engine`, as the old test writes it.
function surfaceRow(name, projectName, details, createdAt, extra = {}) {
  const label = extra.label ?? details.prompt;
  const observations = [{ kind: 'answer', label, value: extra.value ?? 'An answer.', details: { method: 'search-surface', ...details } },
    ...(extra.more ?? [])];
  return { name, project: projectName, providerId: 'recorded-surface', capability: 'answers', series: 'sample', status: 'completed',
    input: extra.input ?? {}, observations, recommendations: [], createdAt };
}

// Rows by hand of the edges project: engines that are blank or kept, a question from the label, two answers in one run.
function edgeSurfaceRows() {
  const prompt = 'Is the engine kept?';
  return [
    surfaceRow('edges: no engine', 'edges', { prompt }, at(20, 0)),
    surfaceRow('edges: an empty engine', 'edges', { prompt, engine: '' }, at(20, 1)),
    surfaceRow('edges: an engine of spaces', 'edges', { prompt, engine: '   ' }, at(20, 2)),
    surfaceRow('edges: an engine with spaces outside', 'edges', { prompt, engine: '  Engine C  ' }, at(20, 3)),
    surfaceRow('edges: an engine after a tab', 'edges', { prompt, engine: '\tEngine C' }, at(20, 4)),
    surfaceRow('edges: an engine that is a number', 'edges', { prompt, engine: 5 }, at(20, 5)),
    surfaceRow('edges: a question from the label', 'edges', { prompt: '   ', engine: 'Engine C' }, at(21, 0),
      { label: 'Asked through the label?', input: { query: 'Asked through the label?' } }),
    surfaceRow('edges: a label that is not the question', 'edges', { engine: 'Engine C' }, at(21, 1),
      { label: 'Not asked?', input: { query: 'Asked otherwise?' } }),
    surfaceRow('edges: a question of a tab alone', 'edges', { prompt: '\t', engine: 'Engine C' }, at(21, 2)),
    surfaceRow('edges: an empty answer', 'edges', { prompt: 'Is an empty answer counted?', engine: 'Engine C' }, at(21, 3),
      { value: '  ' }),
    surfaceRow('edges: no answer returned', 'edges', { prompt: 'Is an empty answer counted?', engine: 'Engine C' }, at(21, 4)),
  ].map((row) => {
    if (row.name !== 'edges: no answer returned') return row;
    const details = { prompt: 'Is an empty answer counted?', engine: 'Engine C', method: 'search-surface', status: 'no answer returned' };
    return { ...row, observations: [{ kind: 'answer-availability', label: details.prompt, value: null, details }] };
  });
}

// The parts of the 300 questions and engines of the group keys: quotes, escapes, control characters, emoji, other
// scripts. A question cannot hold U+0000: PostgreSQL refuses it in `jsonb`.
const controls = Array.from({ length: 31 }, (_, index) => String.fromCodePoint(index + 1));
const keyQuestions = [
  'Plain question?', 'A "quoted" word?', 'A back\\slash?', 'A slash / here?', 'Tags <b> & more?', 'Tab\there?', 'Line\nbreak?',
  'Carriage\rreturn?', 'Form\ffeed?', 'Back\bspace?', 'Delete \u007f sign?', 'Line   separator?', 'Paragraph   separator?',
  'Smile \u{1F600}?', 'Family \u{1F468}‍\u{1F469}‍\u{1F467}?', 'Flag \u{1F1F5}\u{1F1F9}?', 'Last plane \u{10FFFD}?',
  'Café?', 'Café?', 'Été?', 'باب?', 'Здравствуй?',
  '你好?', 'こんにちは?', '한국어?', 'Zero​width?', 'No break?', ' Leading space?',
  'Trailing space? ', '\t', 'null', '[]', '"', '\\', '\\u0041', 'Ends with a backslash\\', '{"key": "value"}', 'Non-character ￾?',
  ...controls.map((sign) => 'Control ' + sign + ' sign?'),
];
const keyEngines = [undefined, '', '   ', 'Engine', ' Engine ', '\tEngine', 'Engine "quoted"', 'Engine \u{1F600}', 'Moteur é',
  'Engine\nline', 'null'];

// The engine a group carries: PostgreSQL's `trim` drops spaces only, and an empty engine is none.
function groupEngine(engine) {
  if (typeof engine !== 'string') return null;
  return engine.replace(/^ +| +$/g, '') || null;
}

// 300 pairs that make 300 groups: each question with an engine in turn, the plain question with each engine, then seeded
// pairs of questions and engines.
export function keyPairs(seeded) {
  const random = seeded(5027);
  const seen = new Set();
  const pairs = [];
  const add = (question, engine) => {
    const mark = JSON.stringify([question, groupEngine(engine)]);
    if (seen.has(mark) || pairs.length >= 300) return;
    seen.add(mark);
    pairs.push([question, engine]);
  };
  keyQuestions.forEach((question, index) => add(question, keyEngines[index % keyEngines.length]));
  for (const engine of keyEngines) add('Plain question?', engine);
  while (pairs.length < 300) add(random.pick(keyQuestions) + ' ' + random.pick(keyQuestions), random.pick(keyEngines));
  return pairs;
}

function keyRows(seeded) {
  return keyPairs(seeded).map(([question, engine], index) => {
    const details = engine === undefined ? { prompt: question } : { prompt: question, engine };
    return surfaceRow('keys: ' + (index + 1), 'keys', details, at(100 + Math.floor(index / 10), index % 10));
  });
}

// Captures made by the old provider, with the series the old run route gives them.
export async function captureRuns(tools, captures, owners = projects) {
  const { runProvider, listProviders } = await tools.old('packages/providers/dist/index.js');
  const { seriesFor } = await tools.old('apps/api/dist/research.service.js');
  const runs = [];
  for (const capture of captures) {
    const owner = owners.find((item) => item.name === capture.project);
    const request = { providerId: 'answer-evidence', capability: 'answers', input: capture.input };
    const sampleFields = listProviders({ tenantId: owner.tenant }).find((provider) => provider.id === 'answer-evidence')
      ?.operations.answers?.sampleFields ?? [];
    const context = { domain: owner.domain, market: owner.market, language: owner.language, tenantId: owner.tenant };
    const result = await runProvider('answer-evidence', 'answers', capture.input, context);
    runs.push({ name: capture.name, project: capture.project, providerId: 'answer-evidence', capability: 'answers', input: capture.input,
      series: seriesFor(owner, request, sampleFields), status: 'completed', observations: result.observations,
      recommendations: result.recommendations, createdAt: capture.createdAt });
  }
  return runs;
}

// The row of the old test whose citations carry another engine than their answer (line 79), and its row of a surface that
// returned no answer (lines 83-84).
function oldTestSurfaceRows(first) {
  const ambiguous = first.observations.map((item) => {
    if (item.kind !== 'citation') return item;
    return { ...item, details: { ...item.details, engine: 'Different engine' } };
  });
  const noAnswer = [{ kind: 'answer-availability', label: query, value: null,
    details: { prompt: query, engine: 'Recorded engine', method: 'search-surface', status: 'no answer returned' } }];
  const row = (name, observations, second) => ({ name, project: 'observed gaps', providerId: 'recorded-surface', capability: 'answers',
    series: 'sample', status: 'completed', input: {}, observations, recommendations: [], createdAt: at(second, 100_001) });
  return [row('old test: citations of another engine', ambiguous, 10), row('old test: no answer returned', noAnswer, 11)];
}

export async function projectReportWorld(tools) {
  const captured = await captureRuns(tools, [...oldTestCaptures(), ...edgeCaptures()]);
  const first = captured.find((run) => run.name === 'old test: first');
  const foreign = surfaceRow('foreign: one answer', 'foreign', { prompt: query, engine: 'Recorded engine' }, at(30, 0));
  const rows = [...captured, ...oldTestSurfaceRows(first), ...edgeSurfaceRows(), ...keyRows(tools.seeded), foreign];
  const runs = rows.map((run) => ({ ...run, id: idFor('reports', 'run ' + run.name) }));
  return { from: ['apps/api/test/project-reports.test.mjs', 'apps/api/src/citation-dataset.ts'], projects, runs };
}

export async function storeWorld(session, world, { insertProject, insertRun }) {
  for (const item of world.projects) await insertProject(session.raw, { ...item, name: item.title });
  const projectId = Object.fromEntries(world.projects.map((item) => [item.name, item.id]));
  for (const run of world.runs) await insertRun(session.raw, { ...run, projectId: projectId[run.project] });
  return { projects: projectId, runs: Object.fromEntries(world.runs.map((run) => [run.name, run.id])) };
}
