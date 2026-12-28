import assert from 'node:assert/strict';
import { createServer } from 'node:http';
import { once } from 'node:events';
import { test } from 'node:test';
import { pageAudit } from '../dist/audit.js';
import { listProviders, registerPageRule } from '../dist/index.js';

const pageRule = 'structured-page-evidence';
const domain = 'publisher.example';
const origin = 'https://' + domain;
const ctx = { domain, language: 'en', market: 'US' };
const context = 'https://schema.org';
const block = (payload) => '<script type="application/ld+json">' + JSON.stringify(payload) + '</script>';
const shell = (data) => '<html><title>Field guide</title><body><h1>Field guide</h1>' + data + '</body></html>';
const scan = (data) => pageAudit.run('audit', { html: shell(data), pageRule }, ctx);
const summary = (result) => result.observations.find((o) => o.kind === 'structured-page-coverage');
const fields = (result) => result.observations.filter((o) => o.kind === 'structured-page-field');
const actions = (result) => result.recommendations.filter((r) => result.observations[r.evidence[0]]?.kind === 'structured-page-field');
const graph = {
  '@context': context, '@graph': [
    { '@type': ['Article', 'Report'], headline: 'Evidence guide', datePublished: '2026-09-01' },
    { '@type': 'FAQPage', mainEntity: [
      { '@type': 'Question', name: 'When is the office open?', acceptedAnswer: { '@type': 'Answer', text: 'Weekdays.' } },
      { '@type': 'Question', name: 'How can I apply?' },
    ] },
  ],
};

test('selecting the rule preserves literal evidence, script positions and the exact missing-field action', async () => {
  const result = await scan(block({ '@context': context, '@type': 'Organization' }) + block(graph));
  const coverage = summary(result);
  assert.equal(coverage.value, 'inspected');
  assert.deepEqual(coverage.details.entities, { articles: 1, faqPages: 1, questions: 2, answers: 1 });
  const answer = fields(result).find((o) => o.label === 'Answer text');
  assert.equal(answer.value, 'Weekdays.');
  assert.deepEqual([answer.url, answer.details.method, answer.details.rule, answer.details.block, answer.details.pointer],
    [origin + '/', 'snapshot', pageRule, 2, '/@graph/1/mainEntity/0/acceptedAnswer/text']);
  const [action] = actions(result);
  assert.equal(actions(result).length, 1);
  assert.equal(action.title, 'Review Question acceptedAnswer');
  const missing = result.observations[action.evidence[0]];
  assert.equal(missing.details.state, 'absent on node');
  assert.equal(missing.details.pointer, '/@graph/1/mainEntity/1');
  assert.equal(missing.details.property, 'acceptedAnswer');
});

test('unsupported representations and identified fragments retain uncertainty alongside usable fields', async () => {
  const result = await scan('<script type="application/ld+json">{</script>' + block([
    { '@context': 'https://vocab.example/', '@type': 'Article', headline: 'Unrelated vocabulary' },
    { '@context': context, '@type': 'FAQPage', mainEntity: [{ '@id': '#question' }, {
      '@type': 'Question', name: { '@value': 'A question', '@language': 'en' },
      acceptedAnswer: { '@type': 'ItemList' },
    }, { '@context': 'https://vocab.example/', '@type': 'Question' }] },
    { '@context': { '@vocab': 'https://schema.org/' }, '@type': 'https://schema.org/NewsArticle',
      '@id': '#guide', headline: 'A'.repeat(210) },
    { '@context': context, '@type': 'BlogPosting', 'https://schema.org/headline': 'Expanded term' },
  ]));
  assert.equal(summary(result).value, 'partial');
  assert.deepEqual(summary(result).details.entities, { articles: 1, faqPages: 1, questions: 1, answers: 0 });
  assert.equal(summary(result).details.limitations.find((item) => /parsed/.test(item.reason)).block, 1);
  const headline = fields(result).find((o) => o.label === 'NewsArticle headline');
  assert.equal(headline.value.length, 160);
  assert.equal(headline.details.truncated, true);
  assert.equal(fields(result).find((o) => o.label === 'Question name').value, 'uninspected value');
  assert.equal(actions(result).length, 0);
});

test('empty or unselected markup and finite scan bounds retain distinct evidence states', async () => {
  const plain = await pageAudit.run('audit', { html: shell(block(graph)) }, ctx);
  assert.equal(summary(plain), undefined);
  assert.equal(summary(await scan('<article itemscope></article>')).value, 'no JSON-LD blocks');
  const many = await scan(block(Array.from({ length: 80 }, () => ({ '@context': context, '@type': 'Article', headline: 'Guide', datePublished: '' }))) +
    block({ '@context': context, '@type': 'Article' }).repeat(16));
  assert.equal(summary(many).value, 'partial');
  assert.ok(summary(many).details.visited <= 64);
  assert.equal(summary(many).details.scripts, 17);
  assert.equal(summary(many).details.parsed, 16);
  const date = fields(many).find((o) => o.label === 'Article datePublished');
  assert.equal(date.details.state, 'empty');
  assert.equal(date.details.pointer, '/0/datePublished');
  const nested = await scan(block(Array.from({ length: 12 }).reduce((item) => [item], graph)));
  assert.equal(summary(nested).value, 'partial');
  assert.equal(summary(nested).details.entities.articles, 0);
  const unicode = await scan(block({ '@context': context, '@type': 'Article',
    headline: '⭐'.repeat(159) + '📚Z', datePublished: '\0x\ud800' }));
  assert.equal(fields(unicode)[0].value, '⭐'.repeat(159) + '📚');
  assert.equal(fields(unicode)[1].value, '\uFFFDx\uFFFD');
});

test('the provider manifest advertises operator opt-in rules and rejects unknown IDs', async () => {
  const id = 'publisher-optional-rule';
  assert.throws(() => registerPageRule({ id, version: 1, optIn: 'false', inspect: () => [] }), /must be a boolean/);
  registerPageRule({ id, version: 1, optIn: true, inspect: () => [{ observation: { kind: id, label: 'Publisher', value: 1 } }] });
  const field = listProviders().find((p) => p.id === 'page-audit').operations.audit.fields.find((f) => f.name === 'pageRule');
  assert.ok(field.options.includes(pageRule) && field.options.includes(id));
  const selected = await pageAudit.run('audit', { html: shell(''), pageRule: id }, ctx);
  assert.ok(selected.observations.some((o) => o.kind === id));
  assert.equal(summary(selected), undefined);
  assert.ok(!(await scan('')).observations.some((o) => o.kind === id));
  await assert.rejects(pageAudit.run('audit', { html: shell(''), pageRule: 'uninstalled' }, ctx), /Unknown optional page rule/);
});

test('the scoped HTTP collection path follows robots and records the final URL of the inspected HTML', async (t) => {
  const requests = [];
  const server = createServer((req, res) => {
    requests.push(req.url);
    if (req.url === '/robots.txt') return res.end('User-agent: *\nDisallow: /draft');
    if (req.url === '/') { res.writeHead(302, { location: '/guide' }); return res.end(); }
    res.writeHead(200, { 'content-type': 'text/html' });
    res.end(shell(block(graph) + '<a href="/draft">Draft</a>'));
  });
  server.listen(0, '127.0.0.1');
  await once(server, 'listening');
  t.after(() => new Promise((resolve) => server.close(resolve)));
  const result = await pageAudit.run('audit', { pageRule, maxPages: 2 }, ctx, async (url, project) => {
    assert.equal(url.origin, origin);
    assert.equal(project, domain);
    const response = await fetch('http://127.0.0.1:' + server.address().port + url.pathname, { redirect: 'manual' });
    return { body: await response.text(), headers: response.headers, status: response.status };
  });
  assert.deepEqual(requests, ['/robots.txt', '/', '/guide']);
  assert.equal(summary(result).url, origin + '/guide');
  assert.equal(summary(result).details.method, 'http');
  assert.ok(result.observations.some((o) => o.kind === 'collection-error' && o.url === origin + '/draft'));
  assert.ok(fields(result).every((o) => o.url === origin + '/guide'));
});
