// SPDX-License-Identifier: Apache-2.0
// One scenario per rule of US3 (spec 024), named after the rule: the runs that show each branch and edge, and the reads
// of the old code over them. Every run is made up; the old queries decide what comes out.
import { createHash } from 'node:crypto';
import { idFor } from './figures.mjs';

const moment = '2026-06-15T12:00:00.000Z';
const dayMs = 86400000;
const ago = (days) => new Date(Date.parse(moment) - days * dayMs).toISOString();
const tenant = 'g24';
const series = (digit) => digit.repeat(64);

const sources = (name) => ['apps/api/src/' + name + '.ts'];

function maker(scope, values = {}) {
  const project = { id: idFor(scope, 'project'), tenant, name: 'Rule ' + scope, domain: 'example.com', market: 'US', language: 'en', ...values };
  let count = 0;
  const run = (label, fields) => {
    count += 1;
    return { id: idFor(scope, 'run:' + label), label, projectId: project.id, providerId: 'serpapi', capability: 'answers', series: series('a'),
      status: 'completed', input: { prompt: 'Who sells tea?' }, createdAt: ago(1), ...fields };
  };
  return { project, run, count: () => count };
}

const context = { prompt: 'Who sells tea?', engine: 'Measured engine', method: 'search-surface', model: 'model-a', market: 'US', language: 'en' };

function answer(details = {}, value = 'A captured answer.', label = 'Who sells tea?') {
  return { kind: 'answer', label, value, details: { ...context, ...details } };
}

// What counts as an answer, and that its place in the list is its identity.
function whatCounts() {
  const { project, run } = maker('rule:answer');
  const one = (label, finding, receipt = label) => run(label, { observations: [{ ...finding, details: { ...finding.details, supplierSearchId: receipt } }] });
  const runs = [
    one('a text answer', answer()),
    one('an empty text', answer({}, '')),
    one('a space only', answer({}, ' ')),
    one('a tab only counts, trim takes spaces', answer({}, '\t')),
    one('a line break only counts', answer({}, '\n')),
    one('a no-break space only counts', answer({}, ' ')),
    one('a number is no answer', answer({}, 42)),
    one('null is no answer', answer({}, null)),
    one('kind Answer in capitals is no answer', { ...answer(), kind: 'Answer' }),
    one('no answer returned', { kind: 'answer-availability', label: 'Who sells tea?', value: null, details: { ...context, status: 'no answer returned' } }),
    one('another availability status', { kind: 'answer-availability', label: 'Who sells tea?', value: null, details: { ...context, status: 'answer returned' } }),
    one('the status in capitals', { kind: 'answer-availability', label: 'Who sells tea?', value: null, details: { ...context, status: 'No answer returned' } }),
    run('two answers and a finding between them', { observations: [answer({ supplierSearchId: 'pair' }), { kind: 'source', label: 'Supplier', value: 'x' },
      answer({ supplierSearchId: 'pair', prompt: 'Who sells coffee?' }, 'Another answer.', 'Who sells coffee?')] }),
    run('a run that is not completed', { status: 'failed', observations: [answer({ supplierSearchId: 'failed' })] }),
    run('a run that is queued', { status: 'queued', observations: [answer({ supplierSearchId: 'queued' })] }),
  ];
  return { file: 'rule-what-counts-as-an-answer', from: sources('answer-measurements').concat(sources('citation-dataset')),
    name: 'what counts as an answer', steps: [{ projects: [project] }, { runs }, { read: 'answers', projectId: project.id },
      { read: 'questions', projectId: project.id }] };
}

const missingWords = ['', ' ', '  unknown  ', 'unknown', 'UNKNOWN', 'Unknown', 'unspecified', 'Unspecified', 'unavailable', 'not supplied',
  'Not Supplied', 'not reported', 'n/a', 'N/A', 'auto', 'AUTO', 'default', 'Default ', '\tunknown', 'unknown.', 'none', 'null', 'not-reported',
  'n / a', 'İ', 'ünknown', 'Engine G', ' Engine G ', 'engine g'];

// What an answer is matched by: the selectors, the words that count as missing, the prompt from the details or the label.
function selectors() {
  const { project, run } = maker('rule:selectors');
  const runs = [];
  for (const field of ['engine', 'method', 'model', 'market', 'language']) {
    for (const word of missingWords) {
      runs.push(run(field + ' ' + JSON.stringify(word), { observations: [answer({ [field]: word, supplierSearchId: field + ':' + word })] }));
    }
    for (const value of [42, null, true, { name: 'x' }, ['x']]) {
      runs.push(run(field + ' as ' + JSON.stringify(value), { observations: [answer({ [field]: value, supplierSearchId: field + ':' + JSON.stringify(value) })] }));
    }
    const without = { ...context };
    delete without[field];
    runs.push(run(field + ' left out', { observations: [{ kind: 'answer', label: 'Who sells tea?', value: 'x', details: { ...without, supplierSearchId: field + ':none' } }] }));
  }
  const prompt = (label, details, findingLabel, input) => run(label, { input, observations: [{ kind: 'answer', label: findingLabel, value: 'x',
    details: { ...context, ...details, supplierSearchId: 'prompt:' + label } }] });
  runs.push(
    prompt('prompt from the details', { prompt: 'Asked in details' }, 'Another label', { prompt: 'Who sells tea?' }),
    prompt('blank prompt, label equals the input prompt', { prompt: '  ' }, 'Who sells tea?', { prompt: 'Who sells tea?' }),
    prompt('blank prompt, label equals the input query', { prompt: '' }, 'tea shop', { query: 'tea shop' }),
    prompt('no prompt, label differs from the input', { prompt: undefined }, 'Something else', { prompt: 'Who sells tea?' }),
    prompt('no prompt, label differs only in case', { prompt: undefined }, 'who sells tea?', { prompt: 'Who sells tea?' }),
    prompt('no prompt, label with spaces around', { prompt: undefined }, ' Who sells tea? ', { prompt: 'Who sells tea?' }),
    prompt('no prompt, blank label equal to a blank input prompt', { prompt: undefined }, ' ', { prompt: ' ' }),
    prompt('prompt as a number', { prompt: 7 }, 'Who sells tea?', { prompt: 'Who sells tea?' }),
    prompt('prompt with spaces around is kept as written', { prompt: '  Who sells tea?  ' }, 'x', {}),
    prompt('prompt outside the basic plane', { prompt: 'Wer verkauft 🍵 in 東京?' }, 'x', {}),
    prompt('prompt a word of missing is still a prompt', { prompt: 'unknown' }, 'x', {}),
  );
  return { file: 'rule-answer-selectors', from: sources('answer-measurements').concat(sources('citation-dataset')),
    name: 'what an answer is matched by', steps: [{ projects: [project] }, { runs }, { read: 'answers', projectId: project.id },
      { read: 'questions', projectId: project.id }] };
}

// Older collectors copied a setting of the request into the model, market or language.
function olderCollectors() {
  const { project, run } = maker('rule:collectors');
  const runs = [];
  const providers = ['dataforseo', 'grok-search', 'brave-answers', 'exa-answer', 'you-research', 'serpapi'];
  for (const providerId of providers) {
    for (const method of ['model-api', 'search-surface']) {
      const base = { method, supplierSearchId: providerId + ':' + method };
      const cases = [
        ['model copied', { model: 'requested' }, { model: 'requested' }],
        ['model from the supplier', { model: 'requested', modelSource: 'provider' }, { model: 'requested' }],
        ['model source other', { model: 'requested', modelSource: 'request' }, { model: 'requested' }],
        ['model differs from the request', { model: 'served-v2' }, { model: 'requested' }],
        ['model differs, request model not text', { model: 'served-v2' }, { model: 7 }],
        ['model without a request model', { model: 'served-v2' }, {}],
        ['market and language with their sources', { marketSource: 'provider', languageSource: 'request' }, {}],
        ['market and language sources null', { marketSource: null, languageSource: null }, {}],
        ['market and language without sources', {}, {}],
      ];
      for (const [name, details, input] of cases) {
        runs.push(run(providerId + ' ' + method + ' ' + name, { providerId, input: { prompt: 'Who sells tea?', ...input },
          observations: [answer({ ...base, supplierSearchId: base.supplierSearchId + ':' + name, ...details })] }));
      }
    }
  }
  return { file: 'rule-older-collectors', from: sources('answer-measurements'), name: 'older collectors',
    steps: [{ projects: [project] }, { runs }, { read: 'answers', projectId: project.id }] };
}

// First capture: the sample key, numbering inside a run, the oldest run wins, and it is decided before the window.
function firstCapture() {
  const { project, run } = maker('rule:first-capture');
  const ledger = (searchIds) => ({ kind: 'collection-receipt', label: 'Supplier requests', value: searchIds.length,
    details: { receipts: searchIds.map((searchId) => ({ searchId })) } });
  const runs = [
    run('import, first', { createdAt: ago(20), input: { prompt: 'Who sells tea?', answer: 'Saved' }, observations: [answer({ method: 'import' })] }),
    run('import again, later', { createdAt: ago(2), input: { prompt: 'Who sells tea?', answer: 'Saved' }, observations: [answer({ method: 'import' })] }),
    run('import of keys in another order', { createdAt: ago(2), input: { answer: 'Saved', prompt: 'Who sells tea?' }, observations: [answer({ method: 'import' })] }),
    run('import of another text', { createdAt: ago(2), input: { prompt: 'Who sells tea?', answer: 'Changed' }, observations: [answer({ method: 'import' })] }),
    run('receipt, first', { createdAt: ago(10), observations: [answer({ supplierSearchId: 'search-1' })] }),
    run('receipt fetched again', { createdAt: ago(3), observations: [answer({ supplierSearchId: 'search-1' })] }),
    run('receipt with spaces around', { createdAt: ago(3), observations: [answer({ supplierSearchId: ' search-1 ' })] }),
    run('receipt blank: the run counts', { createdAt: ago(3), observations: [answer({ supplierSearchId: '   ' })] }),
    run('receipt as a number: the run counts', { createdAt: ago(3), observations: [answer({ supplierSearchId: 12 })] }),
    run('serpapi ledger with two receipts: the last counts', { createdAt: ago(9), observations: [answer(), ledger(['initial', 'final-a'])] }),
    run('serpapi with the same final receipt', { createdAt: ago(4), observations: [answer({ supplierSearchId: 'final-a' })] }),
    run('serpapi ledger with one receipt', { createdAt: ago(4), observations: [answer(), ledger(['only-b'])] }),
    run('serpapi two ledgers: no receipt', { createdAt: ago(4), observations: [answer(), ledger(['x']), ledger(['y'])] }),
    run('serpapi ledger with a number as receipt', { createdAt: ago(4), observations: [answer(), ledger([5])] }),
    run('serpapi ledger, last receipt blank', { createdAt: ago(4), observations: [answer(), ledger(['z', ' '])] }),
    run('serpapi ledger with two answers: no receipt', { createdAt: ago(4), observations: [answer(), answer({ prompt: 'Who sells coffee?' }), ledger(['two'])] }),
    run('another supplier with a ledger: no receipt', { providerId: 'dataforseo', createdAt: ago(4), observations: [answer(), ledger(['final-a'])] }),
    run('two equal answers in one run are numbered', { createdAt: ago(5), observations: [answer({ supplierSearchId: 'twice' }), answer({ supplierSearchId: 'twice' })] }),
    run('the same pair again later: both are repeats', { createdAt: ago(1), observations: [answer({ supplierSearchId: 'twice' }), answer({ supplierSearchId: 'twice' })] }),
    run('three of them later: the third is new', { createdAt: ago(1), observations: [answer({ supplierSearchId: 'twice' }), answer({ supplierSearchId: 'twice' }),
      answer({ supplierSearchId: 'twice' })] }),
    { ...run('same moment, smaller id', { createdAt: ago(6), observations: [answer({ supplierSearchId: 'tie' })] }), id: '00000000-0000-4000-8000-000000000001' },
    { ...run('same moment, larger id', { createdAt: ago(6), observations: [answer({ supplierSearchId: 'tie' })] }), id: 'ffffffff-ffff-4fff-bfff-ffffffffffff' },
    run('an old capture fetched again inside the window does not count there', { createdAt: ago(40), observations: [answer({ supplierSearchId: 'older' })] }),
    run('its repeat inside the window', { createdAt: ago(2), observations: [answer({ supplierSearchId: 'older' })] }),
    run('another series is another answer', { series: series('b'), createdAt: ago(2), observations: [answer({ supplierSearchId: 'search-1' })] }),
    run('another supplier is another answer', { providerId: 'dataforseo', createdAt: ago(2), observations: [answer({ supplierSearchId: 'search-1' })] }),
  ];
  const windows = { baselineFrom: ago(30).slice(0, 10), baselineTo: ago(8).slice(0, 10), currentFrom: ago(7).slice(0, 10), currentTo: ago(0).slice(0, 10) };
  return { file: 'rule-first-capture', from: sources('answer-measurements').concat(sources('citation-dataset')), name: 'first capture',
    steps: [{ projects: [project] }, { runs }, { read: 'answers', projectId: project.id }, { read: 'questions', projectId: project.id },
      { read: 'dashboard', tenant, projectId: project.id, days: '7' }, { read: 'cohorts', tenant, projectId: project.id, query: windows }] };
}

// Whether a mention or cited-pages finding belongs to an answer, and when mentioned and cited are known.
function mentionedCited() {
  const { project, run } = maker('rule:mentioned-cited');
  const plain = (label, metrics, extra = {}) => run(label, { observations: [answer({ supplierSearchId: label, ...extra }), ...metrics.map((metric) =>
    ({ ...metric, details: { ...context, supplierSearchId: label, ...extra, ...metric.details } }))] });
  const mention = (value, details = {}) => ({ kind: 'mention', label: 'Project', value, details });
  const cited = (value, details = {}) => ({ kind: 'cited-pages', label: 'Owned pages', value, details });
  const citation = (url, details = {}) => ({ kind: 'citation', label: 'Page', value: 'Reference', url, details });
  const runs = [
    plain('mentioned 1', [mention(1)]), plain('mentioned 0', [mention(0)]), plain('mentioned 2 is unknown', [mention(2)]),
    plain('mentioned as text', [mention('1')]), plain('mentioned true', [mention(true)]), plain('mentioned null', [mention(null)]),
    plain('mentioned 0 and 1: any 1 counts', [mention(0), mention(1)]), plain('no mention finding', []),
    plain('cited 3', [cited(3)]), plain('cited 0 with a complete list', [cited(0, { coverage: 'supplied' })]),
    plain('cited 0 without coverage', [cited(0)]), plain('cited 0 with a partial list', [cited(0, { coverage: 'partial' })]),
    plain('cited 0 not supplied', [cited(0, { coverage: 'not supplied' })]), plain('cited 0.5', [cited(0.5)]),
    plain('cited as text', [cited('3')]), plain('cited null', [cited(null)]), plain('cited -1', [cited(-1)]),
    plain('cited 0 and 2: any above 0 counts', [cited(0), cited(2)]),
    plain('sources with ports and user parts', [citation('https://Cited.Example:8443/a'), citation('http://user@cited.example/b'),
      citation('https://www.cited.example/c'), citation('ftp://cited.example/d'), citation('https:/broken'), citation('HTTPS://UPPER.EXAMPLE/E')]),
    run('two answers in one context: metrics belong to none', { observations: [answer({ supplierSearchId: 'two' }), answer({ supplierSearchId: 'two' }, 'Other.'),
      { ...mention(1), details: { ...context, supplierSearchId: 'two' } }] }),
    run('two answers at different capture times', { observations: [answer({ supplierSearchId: 'times', observedAt: '2026-06-10T10:00:00Z' }),
      answer({ supplierSearchId: 'times', observedAt: '2026-06-10T11:00:00Z' }), { ...mention(1), details: { ...context, supplierSearchId: 'times',
        observedAt: '2026-06-10T10:00:00Z' } }] }),
    run('a no-answer beside an answer', { observations: [answer({ supplierSearchId: 'mixed' }), { kind: 'answer-availability', label: 'Who sells tea?',
      value: null, details: { ...context, supplierSearchId: 'mixed', status: 'no answer returned' } }, { ...mention(1), details: { ...context, supplierSearchId: 'mixed' } }] }),
  ];
  for (const field of ['prompt', 'engine', 'method', 'model', 'market', 'language', 'observedAt']) {
    runs.push(run('a metric with another ' + field, { observations: [answer({ supplierSearchId: 'field:' + field, observedAt: '2026-06-10T10:00:00Z' }),
      { ...mention(1), details: { ...context, observedAt: '2026-06-10T10:00:00Z', [field]: 'other', supplierSearchId: 'field:' + field } }] }));
    runs.push(run('a metric without ' + field, { observations: [answer({ supplierSearchId: 'missing:' + field, observedAt: '2026-06-10T10:00:00Z' }),
      { ...mention(1), details: Object.fromEntries(Object.entries({ ...context, observedAt: '2026-06-10T10:00:00Z' }).filter(([key]) => key !== field)) }] }));
  }
  runs.push(run('a metric with another receipt still belongs', { observations: [answer({ supplierSearchId: 'receipt-a' }),
    { ...mention(1), details: { ...context, supplierSearchId: 'receipt-b' } }] }));
  return { file: 'rule-mentioned-and-cited', from: sources('answer-measurements'), name: 'mentioned, cited',
    steps: [{ projects: [project] }, { runs }, { read: 'answers', projectId: project.id }, { read: 'dashboard', tenant, projectId: project.id, days: '30' }] };
}

// The bucket of a question, in the order of its tests, and what is an own page or a competitor.
function buckets() {
  const { project, run } = maker('rule:buckets', { domain: 'example.com' });
  const details = { ...context };
  const metric = (value, coverage, extra = {}) => ({ kind: 'cited-pages', label: 'Owned pages', value,
    details: { ...details, ...(coverage === undefined ? {} : { coverage }), ...extra } });
  const link = (url, extra = {}) => ({ kind: 'citation', label: 'Page', value: 'Reference', url, details: { ...details, ...extra } });
  const competing = (url, matchedDomain, extra = {}) => link(url, { relationship: 'competing', owned: false, matchedDomain, ...extra });
  const one = (label, findings, fields = {}) => run(label, { input: { prompt: 'Who sells tea?', case: label }, observations: [answer(), ...findings], ...fields });
  const runs = [
    run('no answer', { input: { prompt: 'Who sells tea?', case: 'no answer' }, observations: [{ kind: 'answer-availability', label: 'Who sells tea?', value: null,
      details: { ...details, status: 'no answer returned' } }] }),
    run('two answers in the run', { input: { prompt: 'Who sells tea?', case: 'two answers' }, observations: [answer(), answer({ prompt: 'Who sells coffee?' }), metric(0, 'supplied')] }),
    one('two counts', [metric(0, 'supplied'), metric(1, 'supplied')]),
    one('a finding in another context', [metric(0, 'supplied'), link('https://other.example/a', { engine: 'Another engine' })]),
    one('partial list', [metric(0, 'partial')]),
    one('partial list and two counts: unattributed first', [metric(0, 'partial'), metric(0, 'partial')]),
    one('missing list: no count', []),
    one('missing list: not supplied', [metric(0, 'not supplied')]),
    one('missing list: coverage in capitals', [metric(0, 'Supplied')]),
    one('supplied, unreadable link', [metric(0, 'supplied'), link('https://exa_mple.org/a')]),
    one('supplied, a link without a host', [metric(0, 'supplied'), link('https:///a')]),
    one('count 0 but an own page among the links', [metric(0, 'supplied'), link('https://example.com/a')]),
    one('own page cited', [metric(2, 'supplied'), link('https://example.com/a')]),
    one('own page cited on a subdomain', [metric(1, 'supplied'), link('https://shop.example.com/a')]),
    one('own page cited with www and a port', [metric(1, 'supplied'), link('https://www.example.com:8443/a')]),
    one('own page cited with an end dot', [metric(1, 'supplied'), link('https://example.com./a')]),
    one('own page marked owned', [metric(1, 'supplied'), link('https://partner.example.org/a', { owned: true })]),
    one('own page marked as the project', [metric(1, 'supplied'), link('https://partner.example.org/a', { relationship: 'project' })]),
    one('a look-alike is no own page', [metric(1, 'supplied'), link('https://badexample.com/a')]),
    one('count above 0 without an own link', [metric(1, 'supplied'), link('https://other.example/a')]),
    one('a count without coverage is a missing list here', [metric(2), link('https://example.com/a')]),
    one('empty list', [metric(0, 'supplied')]),
    one('a competitor cited and no own page', [metric(0, 'supplied'), link('https://other.example/a'), competing('https://www.rival.example/b', 'rival.example')]),
    one('a competitor on a subdomain of its domain', [metric(0, 'supplied'), competing('https://shop.rival.example/b', 'Rival.example')]),
    one('a competitor not marked owned false', [metric(0, 'supplied'), link('https://rival.example/b', { relationship: 'competing', matchedDomain: 'rival.example' })]),
    one('a competitor with owned as text', [metric(0, 'supplied'), competing('https://rival.example/b', 'rival.example', { owned: 'false' })]),
    one('a competitor without its domain', [metric(0, 'supplied'), competing('https://rival.example/b', '')]),
    one('a competitor on another host', [metric(0, 'supplied'), competing('https://elsewhere.example/b', 'rival.example')]),
    one('two competitors: the first in the list', [metric(0, 'supplied'), competing('https://second.example/b', 'second.example'),
      competing('https://first.example/a', 'first.example')]),
    one('other sources', [metric(0, 'supplied'), link('https://other.example/a')]),
    one('count as text', [metric('0', 'supplied'), link('https://other.example/a')]),
    one('count null', [metric(null, 'supplied')]),
    run('engine with spaces around is matched as written after trim', { input: { prompt: 'Who sells tea?', case: 'engine' },
      observations: [answer({ engine: '  Measured engine ' }), metric(0, 'supplied', { engine: '  Measured engine ' })] }),
    run('engine unknown is kept as written', { input: { prompt: 'Who sells tea?', case: 'unknown engine' },
      observations: [answer({ engine: 'unknown' }), metric(0, 'supplied', { engine: 'unknown' })] }),
    run('a blank engine is none', { input: { prompt: 'Who sells tea?', case: 'blank engine' },
      observations: [answer({ engine: ' ' }), metric(0, 'supplied', { engine: ' ' })] }),
    run('no question: not kept', { input: { case: 'no question' }, observations: [answer({ prompt: undefined }, 'x', 'A label'), metric(0, 'supplied')] }),
  ];
  const cited = (name, query) => ({ read: 'cited-pages', name, tenant, projectId: project.id, ...query });
  return { file: 'rule-question-buckets', from: sources('citation-dataset').concat(sources('buyer-questions.service')), name: 'the bucket of a question',
    check: showingPages(['cited pages of every owner', 'pages of competitors']),
    steps: [{ projects: [project] }, { runs }, { read: 'questions', projectId: project.id },
      cited('cited pages of every owner', { days: '30' }), cited('pages of competitors', { days: '30', owner: 'competitor', competitors: ['rival.example'] })] };
}

// Ranks: positions, receipts, states, the date of dataforseo, numbering and the 100 keywords.
function ranks() {
  const { project, run } = maker('rule:ranks');
  const rank = (keyword, value, details = {}) => ({ kind: 'rank', label: keyword, value, details });
  const one = (label, finding, fields = {}) => run(label, { capability: 'organic', input: { keyword: finding.label }, observations: [finding], ...fields });
  // A number kept as it was written, which a list of values in this language cannot show.
  const raw = (label, keyword, valueText, fields = {}) => ({ ...one(label, rank(keyword, 0), fields), observations: undefined,
    observationsText: '[{"kind":"rank","label":' + JSON.stringify(keyword) + ',"value":' + valueText + ',"details":{}}]' });
  const runs = [
    one('position 1', rank('position 1', 1)), one('position 0', rank('position 0', 0)), one('position -1', rank('position -1', -1)),
    raw('position written 3.0', 'position 3.0', '3.0'), one('position 2.5', rank('position 2.5', 2.5)), raw('position written 1e3', 'position 1e3', '1e3'),
    raw('position written 3e-0', 'position 3e-0', '3e-0'), raw('position written 2.50', 'position 2.50', '2.50'),
    one('position 2147483647', rank('position 2147483647', 2147483647)), one('position 2147483648', rank('position 2147483648', 2147483648)),
    one('position as text', rank('position as text', '3')), one('position null', rank('position null', null)),
    one('found without position', rank('found', null, { state: 'found' })),
    one('outside 8 returned', rank('outside 8', null, { state: 'not in returned results', returned: 8 })),
    one('outside 0 returned', rank('outside 0', null, { state: 'not in returned results', returned: 0 })),
    one('outside, returned unknown', rank('outside unknown', null, { state: 'not in returned results' })),
    one('outside, returned as text', rank('outside text', null, { state: 'not in returned results', returned: '8' })),
    one('outside, returned 8.5', rank('outside 8.5', null, { state: 'not in returned results', returned: 8.5 })),
    one('outside, returned -1', rank('outside -1', null, { state: 'not in returned results', returned: -1 })),
    one('empty list with 0', rank('empty 0', null, { state: 'empty result list', returned: 0 })),
    one('empty list with 3', rank('empty 3', null, { state: 'empty result list', returned: 3 })),
    one('partial list', rank('partial', null, { state: 'partial result list', returned: 4 })),
    one('state in capitals is unknown', rank('capitals', null, { state: 'Found' })),
    one('a position beats a state', rank('position and state', 5, { state: 'empty result list', returned: 0 })),
    one('dataforseo date in datetime', rank('dataforseo datetime', 3, { taskId: 'task-1', datetime: '2026-06-10 08:00:00 +00:00' }), { providerId: 'dataforseo' }),
    one('dataforseo date with a fraction', rank('dataforseo fraction', 3, { taskId: 'task-2', datetime: '2026-06-10 08:00:00.123456 +02:00' }), { providerId: 'dataforseo' }),
    one('dataforseo observedAt beats datetime', rank('dataforseo both', 3, { taskId: 'task-3', observedAt: '2026-06-11T08:00:00Z', datetime: '2026-06-09 08:00:00 +00:00' }), { providerId: 'dataforseo' }),
    one('datetime of another supplier is ignored', rank('serpapi datetime', 3, { datetime: '2026-06-10 08:00:00 +00:00' })),
    // The capture time is observedAt when it is there, else datetime; an observedAt that is no time does not fall to datetime.
    one('dataforseo observedAt a word, beside a datetime', rank('dataforseo word', 3, { taskId: 'task-4', observedAt: 'yesterday',
      datetime: '2026-06-09 08:00:00 +00:00' }), { providerId: 'dataforseo' }),
    one('dataforseo observedAt a day that does not exist, beside a datetime', rank('dataforseo no day', 3, { taskId: 'task-5',
      observedAt: '2026-02-30T10:00:00Z', datetime: '2026-06-09 08:00:00 +00:00' }), { providerId: 'dataforseo' }),
    one('dataforseo observedAt null, beside a datetime', rank('dataforseo null', 3, { taskId: 'task-6', observedAt: null,
      datetime: '2026-06-09 08:00:00 +00:00' }), { providerId: 'dataforseo' }),
    one('dataforseo observedAt a number, beside a datetime', rank('dataforseo number', 3, { taskId: 'task-7', observedAt: 7,
      datetime: '2026-06-09 08:00:00 +00:00' }), { providerId: 'dataforseo' }),
    one('dataforseo observedAt empty, beside a datetime', rank('dataforseo empty', 3, { taskId: 'task-8', observedAt: '',
      datetime: '2026-06-09 08:00:00 +00:00' }), { providerId: 'dataforseo' }),
    one('dataforseo observedAt in the form of datetime', rank('dataforseo own form', 3, { taskId: 'task-10', observedAt: '2026-06-11 08:00:00 +00:00',
      datetime: '2026-06-09 08:00:00 +00:00' }), { providerId: 'dataforseo' }),
    one('dataforseo task as receipt, first', rank('task receipt', 4, { taskId: 'task-9' }), { providerId: 'dataforseo', createdAt: ago(5) }),
    one('dataforseo task as receipt, again', rank('task receipt', 6, { taskId: 'task-9' }), { providerId: 'dataforseo', createdAt: ago(2) }),
    one('task of another supplier is no receipt, first', rank('task elsewhere', 4, { taskId: 'task-9' }), { createdAt: ago(5) }),
    one('task of another supplier is no receipt, again', rank('task elsewhere', 6, { taskId: 'task-9' }), { createdAt: ago(2) }),
    one('search id beats task, first', rank('search beats task', 4, { supplierSearchId: 's-1', taskId: 't-1' }), { providerId: 'dataforseo', createdAt: ago(5) }),
    one('search id beats task, again with another task', rank('search beats task', 6, { supplierSearchId: 's-1', taskId: 't-2' }), { providerId: 'dataforseo', createdAt: ago(2) }),
    one('blank search id is no receipt', rank('blank search', 4, { supplierSearchId: ' ' })),
    run('one keyword twice in a run is numbered', { capability: 'organic', input: { keyword: 'twice' }, createdAt: ago(3),
      observations: [rank('twice', 2, { supplierSearchId: 'tw' }), rank('twice', 9, { supplierSearchId: 'tw' })] }),
    run('the pair again later', { capability: 'organic', input: { keyword: 'twice' }, createdAt: ago(1),
      observations: [rank('twice', 2, { supplierSearchId: 'tw' }), rank('twice', 9, { supplierSearchId: 'tw' })] }),
    run('newest evidence: later capture wins', { capability: 'organic', createdAt: ago(4), observations: [rank('newest', 7, { observedAt: '2026-06-14T00:00:00Z' })] }),
    run('newest evidence: an older capture in a later run', { capability: 'organic', createdAt: ago(1), observations: [rank('newest', 3, { observedAt: '2026-06-13T00:00:00Z' })] }),
    run('same capture, later run wins', { capability: 'organic', createdAt: ago(2), observations: [rank('same capture', 8, { observedAt: '2026-06-12T00:00:00Z' })] }),
    run('same capture, earlier run', { capability: 'organic', createdAt: ago(3), observations: [rank('same capture', 2, { observedAt: '2026-06-12T00:00:00Z' })] }),
    one('another series is another row', rank('newest', 1), { series: series('b') }),
    one('a rank older than the window', rank('too old', 1), { createdAt: ago(31) }),
    one('a rank captured after 2090 is hidden', rank('future', 1, { observedAt: '2099-01-01T00:00:00Z' })),
    one('a rank of a failed run', rank('failed run', 1), { status: 'failed' }),
    one('keyword outside the basic plane', rank('Tee 🍵 kaufen', 2)),
    one('keyword empty', rank('', 2)),
  ];
  const many = maker('rule:ranks-limit');
  const keywordRuns = [];
  for (let index = 0; index < 101; index += 1) {
    const keyword = 'keyword ' + String(index).padStart(3, '0');
    keywordRuns.push(many.run(keyword, { capability: 'organic', input: { keyword }, createdAt: ago(1 + (index % 7)),
      observations: [rank(keyword, 1 + (index % 50))] }));
  }
  return { file: 'rule-ranks', from: sources('organic-ranks'), name: 'ranks',
    steps: [{ projects: [project, many.project] }, { runs: [...runs, ...keywordRuns] }, { read: 'ranks', projectId: project.id, days: 30 },
      { read: 'ranks', name: 'one day', projectId: project.id, days: 1 }, { read: 'ranks', name: 'the 100 newest of 101 keywords', projectId: many.project.id, days: 30 }] };
}

// Site readings: the newest run per operation and target as typed, then the newest per site that has a number.
function siteReadings() {
  const { project, run } = maker('rule:site-readings');
  const referring = (value) => ({ kind: 'link-metric', label: 'referring domains', value, details: { metric: 'referring_domains' } });
  const visits = (value) => ({ kind: 'domain-metric', label: 'etv', value, details: {} });
  const reading = (label, capability, target, observations, fields = {}) => run(label, { providerId: 'dataforseo', capability,
    input: target === undefined ? {} : { target }, observations, ...fields });
  const runs = [
    reading('backlinks as typed', 'backlinks', 'site-a.example', [referring(10)], { createdAt: ago(9) }),
    reading('backlinks in capitals: the same target', 'backlinks', 'SITE-A.example', [referring(11)], { createdAt: ago(8) }),
    reading('backlinks with www: another target, same site', 'backlinks', 'www.site-a.example', [referring(12)], { createdAt: ago(7) }),
    reading('newest of a target without a number hides the older one', 'backlinks', 'site-b.example', [referring(20)], { createdAt: ago(9) }),
    reading('newer without a number', 'backlinks', 'site-b.example', [], { createdAt: ago(2) }),
    reading('a number as text is none', 'backlinks', 'site-c.example', [referring('30')], { createdAt: ago(2) }),
    reading('a reading of another metric', 'backlinks', 'site-d.example', [{ kind: 'link-metric', label: 'rank', value: 5, details: { metric: 'rank' } }], { createdAt: ago(2) }),
    reading('visits with a path', 'domain', 'https://site-a.example/tools?x=1', [visits(1000.5)], { createdAt: ago(3) }),
    reading('visits labelled otherwise', 'domain', 'site-d.example', [{ kind: 'domain-metric', label: 'ETV', value: 9, details: {} }], { createdAt: ago(3) }),
    reading('visits of the project, no target', 'domain', undefined, [visits(77)], { createdAt: ago(4) }),
    reading('visits of the project, blank target', 'domain', '   ', [visits(78)], { createdAt: ago(5) }),
    reading('visits with a port', 'domain', 'site-e.example:8080', [visits(5)], { createdAt: ago(3) }),
    reading('another operation is not read', 'organic', 'site-a.example', [referring(99)], { createdAt: ago(1) }),
    reading('a failed run is not read', 'backlinks', 'site-a.example', [referring(98)], { createdAt: ago(1), status: 'failed' }),
    reading('a target that is no address', 'backlinks', 'not a site', [referring(1)], { createdAt: ago(2) }),
  ];
  const sites = ['site-a.example', 'site-b.example', 'site-c.example', 'site-d.example', 'site-e.example', 'example.com'];
  const read = (name, extra = {}) => ({ read: 'site-readings', name, projectId: project.id, sites, ...extra });
  return { file: 'rule-site-readings', from: sources('destination-metrics'), name: 'site readings',
    steps: [{ projects: [project] }, { runs }, read('every site'), read('with the own site', { projectSite: 'example.com' }),
      read('as they stood five days ago', { until: ago(5) }), read('no site asked', { sites: [] })] };
}

// Authority of the site: the newest supplier, its two newest runs, scales.
function authority() {
  const make = (scope, domain) => maker(scope, { domain });
  const metric = (target, name, value, scale) => ({ kind: 'link-metric', label: name, value,
    details: { scope: 'backlink-index', target, metric: name, ...(scale === undefined ? {} : { scale }) } });
  const steps = [];
  const projects = [];
  const reads = [];
  const scenarioOf = (name, domain, runsOf) => {
    const made = make('rule:authority:' + name, domain);
    projects.push(made.project);
    steps.push({ runs: runsOf(made.run) });
    reads.push({ read: 'authority', name, projectId: made.project.id, domain });
  };
  const backlinks = (run, label, providerId, created, completed, observations) => run(label, { providerId, capability: 'backlinks',
    createdAt: created, completedAt: completed, input: {}, observations });
  scenarioOf('no reading', 'example.com', () => []);
  scenarioOf('one reading', 'example.com', (run) => [backlinks(run, 'one', 'dataforseo', ago(3), ago(3), [metric('example.com', 'rank', 50, [0, 100]),
    metric('example.com', 'referring_domains', 9)])]);
  scenarioOf('the newest supplier wins, its own two runs', 'example.com', (run) => [
    backlinks(run, 'a old', 'supplier-a', ago(30), ago(30), [metric('example.com', 'rank', 10, [0, 100])]),
    backlinks(run, 'a newer', 'supplier-a', ago(20), ago(20), [metric('example.com', 'rank', 12, [0, 100])]),
    backlinks(run, 'b old', 'supplier-b', ago(25), ago(25), [metric('example.com', 'rank', 400, [0, 1000])]),
    backlinks(run, 'b newest', 'supplier-b', ago(5), ago(5), [metric('example.com', 'rank', 450, [0, 1000])]),
  ]);
  scenarioOf('the end time counts before the start', 'example.com', (run) => [
    backlinks(run, 'created late, completed early', 'supplier-a', ago(1), ago(9), [metric('example.com', 'rank', 1, [0, 10])]),
    backlinks(run, 'created early, completed late', 'supplier-a', ago(9), ago(2), [metric('example.com', 'rank', 2, [0, 10])]),
    backlinks(run, 'no end time', 'supplier-a', ago(3), null, [metric('example.com', 'rank', 3, [0, 10])]),
  ]);
  scenarioOf('another scale gives no rank change', 'example.com', (run) => [
    backlinks(run, 'on 100', 'supplier-a', ago(9), ago(9), [metric('example.com', 'rank', 40, [0, 100]), metric('example.com', 'referring_domains', 5)]),
    backlinks(run, 'on 1000', 'supplier-a', ago(2), ago(2), [metric('example.com', 'rank', 400, [0, 1000]), metric('example.com', 'referring_domains', 8)]),
  ]);
  scenarioOf('the project site with www and a path', 'https://www.Example.com/shop', (run) => [
    backlinks(run, 'read without www', 'supplier-a', ago(2), ago(2), [metric('example.com', 'rank', 3, [0, 10])]),
  ]);
  scenarioOf('a reading of the site with www is not the project site', 'example.com', (run) => [
    backlinks(run, 'with www', 'supplier-a', ago(2), ago(2), [metric('www.example.com', 'rank', 3, [0, 10])]),
  ]);
  scenarioOf('a reading of another scope is not read', 'example.com', (run) => [
    run('other scope', { providerId: 'supplier-a', capability: 'backlinks', createdAt: ago(2), completedAt: ago(2), input: {},
      observations: [{ kind: 'link-metric', label: 'rank', value: 3, details: { scope: 'page', target: 'example.com', metric: 'rank', scale: [0, 10] } }] }),
  ]);
  scenarioOf('a domain that is no site', 'not a site at all', () => []);
  scenarioOf('two runs end at the same time: the larger id is the newer', 'example.com', (run) => [
    backlinks(run, 'same end, first', 'supplier-a', ago(4), ago(2), [metric('example.com', 'rank', 5, [0, 10])]),
    backlinks(run, 'same end, second', 'supplier-a', ago(3), ago(2), [metric('example.com', 'rank', 6, [0, 10])]),
  ]);
  scenarioOf('a domain with a port', 'example.com:8080', (run) => [
    backlinks(run, 'port', 'supplier-a', ago(2), ago(2), [metric('example.com', 'rank', 3, [0, 10])]),
  ]);
  return { file: 'rule-site-authority', from: sources('site-authority'), name: 'authority of the site',
    steps: [{ projects }, ...steps, ...reads] };
}

const pageReads = ['cited-pages', 'other-site-pages'];

function pagesOf(output) {
  if (Array.isArray(output)) return output;
  return output?.pages ?? [];
}

// A read of cited pages named here must list at least one page, or the generator stops: an empty list proves no rule.
export function showingPages(names) {
  return (written) => {
    for (const name of names) {
      const step = written.find((entry) => pageReads.includes(entry.read) && entry.name === name);
      if (!pagesOf(step?.output).length) throw new Error('The cited pages read "' + name + '" lists no page.');
    }
  };
}

// The citations of an answer carry its own question and engine; one that differs makes the answer unattributed.
function citedPageRuns(run) {
  const metric = (value, details) => ({ kind: 'cited-pages', label: 'Owned pages', value, details: { ...details, coverage: 'supplied' } });
  return (label, question, links, fields = {}) => {
    const details = { ...context, prompt: question, ...(fields.engine ? { engine: fields.engine } : {}) };
    const cited = links.map((found) => ({ ...found, details: { ...details, ...found.details } }));
    const observations = [answer(details, 'An answer.', question), metric(fields.owned ?? 0, details), ...cited];
    return run(label, { input: { prompt: question, case: label }, observations, createdAt: fields.createdAt ?? ago(2) });
  };
}

function citationLink(url, extra = {}) {
  const { title, ...details } = extra;
  return { kind: 'citation', label: title ?? 'Page', value: 'Reference', url, details };
}

// A page lists at most ten of the questions that cite it, the first ten in the byte order of the database. Pages cited for
// ten, eleven and twelve questions, in Latin, Cyrillic, Arabic, CJK and emoji.
const manyQuestions = ['東京でお茶', 'Zebra tea', 'apple tea', 'Éclair tea', 'eclair tea', 'Чай онлайн', 'شاي أخضر', 'Tee kaufen', 'thé vert', 'Q10',
  '🍵 matcha', 'q9'];

function questionsOfOnePage() {
  const many = maker('rule:cited-pages-many', { domain: 'example.com' });
  const asked = citedPageRuns(many.run);
  const runs = manyQuestions.map((question, index) => {
    const pages = ['https://twelve.example/p'];
    if (index < 11) pages.push('https://eleven.example/p');
    if (index < 10) pages.push('https://ten.example/p');
    return asked('question ' + (index + 1) + ' of a page', question, pages.map((url) => citationLink(url)), { createdAt: ago(1 + index / 24) });
  });
  return { project: many.project, runs, read: { read: 'cited-pages', name: 'pages cited for 10, 11 and 12 questions', tenant, projectId: many.project.id } };
}

// Pages on other sites: one year back and 500 at most. Two pages cited for two questions sort first, so the year edge shows
// beside the cap; 501 pages cited once fill the rest.
function otherSitePagesOf() {
  const others = maker('rule:other-site-pages', { domain: 'example.com' });
  const asked = citedPageRuns(others.run);
  const overYear = new Date(Date.parse(moment) - 365 * dayMs - 1000).toISOString();
  const pages = Array.from({ length: 501 }, (_, index) => citationLink('https://other-' + String(index).padStart(3, '0') + '.example/p'));
  const runs = [
    asked('501 pages of other sites', 'Q-many', pages),
    asked('exactly a year old', 'Q-year-1', [citationLink('https://edge.example/a-year')], { createdAt: ago(365) }),
    asked('exactly a year old, another question', 'Q-year-2', [citationLink('https://edge.example/a-year')], { createdAt: ago(365) }),
    asked('one second over a year', 'Q-year-1', [citationLink('https://edge.example/a-year-and-a-second')], { createdAt: overYear }),
    asked('one second over a year, another question', 'Q-year-2', [citationLink('https://edge.example/a-year-and-a-second')], { createdAt: overYear }),
  ];
  const read = { read: 'other-site-pages', name: 'at most 500 pages of other sites, a year back', tenant, projectId: others.project.id, competitors: [] };
  return { project: others.project, runs, read };
}

const pageIdOf = (url) => createHash('sha256').update(url, 'utf8').digest('hex');

// What a check of a cited page reads: the stand-in page the old reader would have fetched.
const checkedPage = { state: 'found', body: '<html><body><h1>Tea guide</h1><p>Rule rule:cited-pages sells green tea, and so does rival.example.</p>'
  + '<a href="https://www.example.com/shop">Shop</a> <a href="https://rival.example/">Rival</a></body></html>' };

// The lookup of a cited page by its id: the project first, then the form of the id, then the pages of every answer.
function pageChecks(projectId, competitors) {
  const good = pageIdOf('https://pages.example/a');
  const check = (name, pageId, page = checkedPage, extra = {}) => ({ read: 'cited-page-check', name, tenant, projectId, pageId, competitors, page, ...extra });
  return [
    check('a cited page, read', good),
    check('a page past the 90 days: the lookup has no window', pageIdOf('https://edge.example/ninety-days-and-a-second'), { state: 'gone', body: '' }),
    check('the page of the project, unreadable', pageIdOf('https://example.com/p'), { state: 'unreadable', body: '' }),
    check('refused: the id in upper case', good.toUpperCase()),
    check('refused: an id of 63 characters', good.slice(0, 63)),
    check('refused: an id of 65 characters', good + '0'),
    check('refused: an id no answer cited', pageIdOf('https://unknown.example/')),
    check('refused: the page of an answer set aside', pageIdOf('https://mixed.example/m')),
    check('refused: a bad id on a project of another workspace: the project first', 'x', checkedPage, { tenant: 'g24-other' }),
  ];
}

// Cited pages: address without its fragment, ownership, order, ties, window, owner filter and paging.
function citedPages() {
  const many = questionsOfOnePage();
  const others = otherSitePagesOf();
  const { project, run } = maker('rule:cited-pages', { domain: 'example.com' });
  const link = citationLink;
  const asked = citedPageRuns(run);
  const overBy = (days) => new Date(Date.parse(moment) - days * dayMs - 1000).toISOString();
  const runs = [
    asked('one page twice in a run, one title blank', 'Q1', [link('https://pages.example/a#top', { title: 'Newest title' }), link('https://pages.example/a#end', { title: ' ' })]),
    asked('the same page for another question, an older title', 'Q2', [link('https://pages.example/a', { title: 'Older title' })], { createdAt: ago(3) }),
    asked('a page of the project', 'Q3', [link('https://example.com/p', { relationship: 'project' })], { owned: 1 }),
    asked('a page on the project site without the mark is another site', 'Q3b', [link('https://blog.example.com/b')], { owned: 1 }),
    asked('a competitor marked so', 'Q4', [link('https://rival.example/r', { relationship: 'competing', owned: false, matchedDomain: 'Rival.example' })]),
    asked('a site below two saved competitors', 'Q5', [link('https://shop.deep.rival.example/x')]),
    asked('a site below a saved competitor with www', 'Q6', [link('https://www.saved.example/y')]),
    asked('a page with a port', 'Q7', [link('https://port.example:8443/z?q=1')]),
    asked('a user part sets the answer aside', 'Q7b', [link('https://user@port.example:8443/z?q=1')]),
    asked('a page in capitals', 'Q8', [link('HTTPS://Upper.Example/Path')]),
    asked('an address that is no page sets the answer aside', 'Q9', [link('mailto:a@example.org'), link('/relative')]),
    asked('a citation of another question sets the answer aside', 'Q9b', [link('https://mixed.example/m', { prompt: 'Who sells tea?' })]),
    asked('another engine', 'Q2', [link('https://pages.example/a')], { engine: 'Second engine', createdAt: ago(4) }),
    asked('cited this morning', 'Q12', [link('https://morning.example/m')], { createdAt: ago(0.25) }),
    asked('exactly one day old', 'Q12', [link('https://edge.example/one-day')], { createdAt: ago(1) }),
    asked('exactly 30 days old', 'Q10', [link('https://edge.example/thirty-days')], { createdAt: ago(30) }),
    asked('one second over 30 days', 'Q10', [link('https://edge.example/thirty-days-and-a-second')], { createdAt: overBy(30) }),
    asked('an old citation outside 30 days', 'Q10', [link('https://old.example/o')], { createdAt: ago(40) }),
    asked('exactly 90 days old', 'Q13', [link('https://edge.example/ninety-days')], { createdAt: ago(90) }),
    asked('one second over 90 days', 'Q13', [link('https://edge.example/ninety-days-and-a-second')], { createdAt: overBy(90) }),
    asked('equal counts, address decides', 'Q11', [link('https://tie.example/b'), link('https://tie.example/a')], { createdAt: ago(5) }),
  ];
  const competitors = ['deep.rival.example', 'rival.example', 'saved.example'];
  const read = (name, query) => ({ read: 'cited-pages', name, tenant, projectId: project.id, competitors, ...query });
  const refusals = [['days 0', { days: '0' }], ['days 366', { days: '366' }], ['days 1.5', { days: '1.5' }], ['days empty', { days: '' }],
    ['owner unknown', { owner: 'mine' }], ['owner in capitals', { owner: 'Project' }], ['limit 0', { limit: '0' }], ['days and owner wrong: days first', { days: 'x', owner: 'x' }],
    ['owner and limit wrong: owner first', { owner: 'x', limit: '0' }],
    ['days 0 on a project of another workspace: days first', { days: '0', tenant: 'g24-other' }],
    ['limit 0 on a project of another workspace: the page first', { limit: '0', tenant: 'g24-other' }],
    ['a project of another workspace', { tenant: 'g24-other' }]];
  const showing = [read('default window of 90 days'), read('one day', { days: '1' }), read('30 days', { days: '30' }), read('365 days', { days: '365' }),
    read('only the project', { owner: 'project' }), read('only competitors', { owner: 'competitor' }), read('only others', { owner: 'other' }),
    read('two per page', { limit: '2' }), read('the second page', { limit: '2', offset: '2' }), read('only others, the second page', { owner: 'other', limit: '2', offset: '2' }),
    read('without saved competitors', { competitors: [] }),
    read('default window of 90 days in a session zone with a clock change', { zone: 'Europe/Berlin' }), many.read];
  return { file: 'rule-cited-pages', from: sources('buyer-questions.service').concat(sources('citation-dataset')), name: 'cited pages',
    check: showingPages([...showing.map((step) => step.name), 'checked pages carry their check', 'pages of other sites', others.read.name]),
    steps: [{ projects: [project, many.project, others.project] }, { runs: [...runs, ...many.runs, ...others.runs] }, ...showing,
      read('after the last page', { offset: '100' }), ...refusals.map(([name, query]) => read('refused: ' + name, query)),
      ...pageChecks(project.id, competitors), read('checked pages carry their check', { days: '365' }),
      { read: 'other-site-pages', name: 'pages of other sites', tenant, projectId: project.id, competitors },
      { read: 'other-site-pages', name: 'a project of another workspace: no page and no refusal', tenant: 'g24-other', projectId: project.id, competitors },
      others.read] };
}

// Two refusals at once: the controller reads the windows, then the pages, then the service reads the project, then
// whether the windows overlap, then the cap of evidence.
function refusalOrder(read, windows) {
  const elsewhere = { tenant: 'g24-other' };
  const overlapping = { baselineTo: windows.currentTo };
  const named = (name, query, extra = {}) => ({ ...read('refused: ' + name, query), ...extra });
  return [
    named('evidence 21', { evidenceLimit: '21' }),
    named('a day that does not exist on a project of another workspace: the day first', { baselineFrom: '2026-02-30' }, elsewhere),
    named('a bad current day and a baseline of 366 days: the baseline first', { baselineFrom: '2025-01-01', baselineTo: '2026-01-01',
      currentFrom: 'today' }),
    named('limit 0 on a project of another workspace: the page first', { limit: '0' }, elsewhere),
    named('evidence x and limit 0: the limit first', { limit: '0', evidenceLimit: 'x' }),
    named('overlapping windows on a project of another workspace: the project first', overlapping, elsewhere),
    named('overlapping windows and evidence 21: the overlap first', { ...overlapping, evidenceLimit: '21' }),
  ];
}

// The order of compared groups: each group differs from the first in one setting, and missing comes first.
function comparedGroups() {
  const { project, run } = maker('rule:compared-groups');
  const base = { ...context, observedAt: undefined };
  const runs = [];
  const variants = [['base', {}]];
  for (const field of ['model', 'engine', 'market', 'method', 'prompt', 'language']) {
    variants.push([field + ' later', { [field]: 'zz ' + field }], [field + ' earlier', { [field]: 'AA ' + field }], [field + ' missing', { [field]: 'unknown' }]);
  }
  variants.push(['series', { series: series('0') }], ['supplier', { providerId: 'aaa-supplier' }]);
  for (const [name, change] of variants) {
    const { series: seriesValue, providerId, ...details } = change;
    for (const [period, day] of [['baseline', 20], ['current', 3]]) {
      runs.push(run(name + ' ' + period, { createdAt: ago(day), series: seriesValue ?? series('a'), providerId: providerId ?? 'serpapi',
        observations: [answer({ ...base, ...details, supplierSearchId: name + period })] }));
    }
  }
  const windows = { baselineFrom: ago(30).slice(0, 10), baselineTo: ago(10).slice(0, 10), currentFrom: ago(9).slice(0, 10), currentTo: ago(0).slice(0, 10) };
  const read = (name, extra = {}) => ({ read: 'cohorts', name, tenant, projectId: project.id, query: { ...windows, ...extra } });
  return { file: 'rule-compared-groups', from: sources('answer-cohorts.service'), name: 'compared groups',
    steps: [{ projects: [project] }, { runs }, read('every group'), read('groups 5 to 7', { limit: '3', offset: '4' }),
      read('evidence 1 per group', { evidenceLimit: '1' }), read('evidence 20 per group', { evidenceLimit: '20' }),
      read('evidence after the last', { evidenceOffset: '100' }), read('evidence 0 refused', { evidenceLimit: '0' }),
      ...refusalOrder(read, windows)] };
}

// The overview for 1, 30 and 365 days with 100 keywords and 50 hosts, and without data; the refusals of days.
function overview() {
  const empty = maker('rule:overview-empty');
  const { project, run } = maker('rule:overview');
  const runs = [];
  for (let index = 0; index < 120; index += 1) {
    const keyword = 'overview keyword ' + String(index).padStart(3, '0');
    runs.push(run('rank ' + index, { capability: 'organic', createdAt: ago(index * 3), input: { keyword },
      observations: [{ kind: 'rank', label: keyword, value: 1 + (index % 20), details: {} }] }));
  }
  for (let index = 0; index < 60; index += 1) {
    const host = (index % 3 === 0 ? 'www.' : '') + 'host-' + String(index % 55).padStart(2, '0') + '.example';
    const details = { ...context, supplierSearchId: 'overview ' + index, engine: index % 5 === 0 ? 'unknown' : 'Engine ' + (index % 3),
      method: index % 7 === 0 ? undefined : 'search-surface' };
    const links = Array.from({ length: 1 + (index % 4) }, (_, link) => ({ kind: 'citation', label: 'Page', value: 'Reference',
      url: 'https://' + host + '/' + link, details }));
    runs.push(run('answer ' + index, { createdAt: ago(index * 6), observations: [answer(details),
      { kind: 'mention', label: 'Project', value: index % 2, details }, ...links] }));
  }
  runs.push(run('a queued run', { status: 'queued', createdAt: ago(2) }), run('a running run', { status: 'running', createdAt: ago(2) }),
    run('a failed run', { status: 'failed', createdAt: ago(2) }), run('a failed run long ago', { status: 'failed', createdAt: ago(400) }));
  const actionRun = runs[0];
  const actions = ['open', 'open', 'in_progress', 'implemented', 'verified', 'dismissed'].map((status, ordinal) => ({ id: idFor('rule:overview', 'action ' + ordinal),
    projectId: project.id, runId: actionRun.id, ordinal, title: 'Action ' + ordinal, reason: 'Made up.', evidence: [0], status, createdAt: ago(500) }));
  const read = (name, days, projectId = project.id) => ({ read: 'dashboard', name, tenant, projectId, days });
  const edges = ['0', '366', '1.5', '', ' 7', '07', '007', '7d', '-1', '1e1', '365.0', '٣'];
  return { file: 'rule-overview', from: sources('dashboard.service').concat(sources('answer-measurements'), sources('organic-ranks')), name: 'the overview',
    steps: [{ projects: [project, empty.project] }, { runs }, { actions }, read('no data', '30', empty.project.id), read('default of 30 days', undefined),
      read('one day', '1'), read('30 days', '30'), read('365 days', '365'),
      ...edges.map((days) => read('days ' + JSON.stringify(days), days)),
      { read: 'dashboard', name: 'a project of another workspace', tenant: 'g24-other', projectId: project.id, days: '30' },
      { read: 'dashboard', name: 'days 0 on a project of another workspace: the project first', tenant: 'g24-other', projectId: project.id, days: '0' }] };
}

// Cited sites: 90 days back from the clock, counted per answer, with www dropped after the count.
function citedSites() {
  const { project, run } = maker('rule:cited-sites');
  const overBy = (days) => new Date(Date.parse(moment) - days * dayMs - 1000).toISOString();
  const cites = (label, urls, createdAt) => run(label, { createdAt, input: { prompt: 'Who sells tea?', case: label },
    observations: [answer({ supplierSearchId: label }), ...urls.map((url) => citationLink(url, { ...context, supplierSearchId: label }))] });
  const runs = [
    cites('exactly 90 days old', ['https://edge-in.example/a'], ago(90)),
    cites('one second over 90 days', ['https://edge-out.example/a'], overBy(90)),
    cites('a site with and without www', ['https://www.both.example/a', 'https://both.example/b'], ago(1)),
    cites('the same site twice in one answer', ['https://twice.example/a', 'https://twice.example/b'], ago(1)),
    cites('a site with a port', ['https://port.example:8443/a'], ago(2)),
  ];
  return { file: 'rule-cited-sites', from: sources('cited-sites').concat(sources('answer-measurements')), name: 'cited sites',
    steps: [{ projects: [project] }, { runs }, { read: 'cited-sites', projectId: project.id }] };
}

export const ruleScenarios = [whatCounts, selectors, olderCollectors, firstCapture, mentionedCited, buckets, ranks, siteReadings, authority,
  citedPages, comparedGroups, overview, citedSites];
