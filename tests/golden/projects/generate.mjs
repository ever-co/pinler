// SPDX-License-Identifier: Apache-2.0
// What the old API answers about projects and the proof that a person runs a site, and two old functions of the web app:
// the first sentence of the ownership panel and the site found in a request. DNS answers come from a stand-in for made-up
// hosts (`.invalid`, `.test`, `.example`), the way the old test of ownership mocks it; every other host is asked for real.
import dns from 'node:dns/promises';
import { syncBuiltinESMExports } from 'node:module';
import { oldApi } from '../bench/old-api.mjs';

const operatorKey = 'g25-operator-key-made-up-000000000000000';
const hour = 3_600_000;
const projectFiles = ['apps/api/src/controller.ts', 'apps/api/src/research.service.ts', 'apps/api/src/dto.ts', 'apps/api/src/access.ts'];
const ownershipFiles = ['apps/api/src/project-ownership.controller.ts', 'apps/api/src/project-ownership.service.ts',
  'packages/providers/src/site-ownership.ts', 'apps/api/test/project-ownership.test.mjs'];

function asPerson(person, path, { method = 'GET', body, raw, workspace } = {}) {
  const named = workspace === undefined ? {} : { 'x-pinler-workspace': workspace };
  return { method, path: '/v1/' + path, body, raw, headers: { authorization: person.authorization, ...named } };
}

function withKey(path, { method = 'GET', body } = {}) {
  return { method, path: '/v1/' + path, body, headers: { authorization: 'Bearer ' + operatorKey } };
}

// TXT records and addresses of made-up hosts. A host without records has none; an error stands for a DNS server that fails.
function standInDns() {
  const records = new Map();
  const { resolveTxt, lookup } = dns;
  const madeUp = (host) => /\.(invalid|test|example)\.?$/i.test(host);
  dns.resolveTxt = async (host) => {
    if (!madeUp(host)) return resolveTxt(host);
    const answer = records.get(host);
    if (answer instanceof Error) throw answer;
    if (!answer) throw Object.assign(new Error('queryTxt ENODATA ' + host), { code: 'ENODATA' });
    return answer;
  };
  dns.lookup = async (host, options) => {
    if (!madeUp(host)) return lookup(host, options);
    throw Object.assign(new Error('getaddrinfo ENOTFOUND ' + host), { code: 'ENOTFOUND' });
  };
  syncBuiltinESMExports();
  const restore = () => {
    dns.resolveTxt = resolveTxt;
    dns.lookup = lookup;
    syncBuiltinESMExports();
  };
  return { records, restore };
}

async function projects(bench) {
  const owner = await bench.person('owner', { email: 'olga.projects@example.test' });
  const other = await bench.person('other', { email: 'otto.other@example.test' });
  const viewer = await bench.person('viewer', { email: 'vera.viewer@example.test' });
  const create = (name, body, person = owner) => bench.step(name, asPerson(person, 'projects', { method: 'POST', body }));
  const list = (name, query = '', person = owner, workspace) => bench.step(name, asPerson(person, 'projects' + query, { workspace }));

  await list('a new workspace has no project');
  const first = (await create('a name and a domain, market and language by default', { name: 'Slotwise', domain: 'slotwise.invalid' })).json;
  await create('name and domain trimmed, the domain in lower case', { name: '  Café Lumière  ', domain: ' Cafe-Lumiere.Example.TEST ' });
  await create('a market and a language with a region', { name: 'Brotzeit', domain: 'brotzeit.example', market: 'DE', language: 'de-DE' });
  await create('a language of three letters', { name: 'Kaffee', domain: 'kaffee.example', language: 'deu' });
  await create('a name of 160 characters', { name: 'n'.repeat(160), domain: 'long-name.example' });
  await create('a name of 161 characters', { name: 'n'.repeat(161), domain: 'long-name.example' });
  await create('a name of 80 signs outside Latin', { name: '店'.repeat(80), domain: 'shop.example' });
  await create('an empty name', { name: '', domain: 'empty.example' });
  await create('a name of spaces only', { name: '   ', domain: 'spaces.example' });
  await create('a name that is a number', { name: 42, domain: 'number.example' });
  await create('no name', { domain: 'noname.example' });
  await create('no domain', { name: 'No domain' });
  const domains = [
    ['a host without a dot', 'localhost'], ['an address with its scheme', 'https://slotwise.invalid'],
    ['a host with a path', 'slotwise.invalid/path'], ['an IP address', '192.0.2.1'], ['a host with a port', 'slotwise.invalid:8080'],
    ['a sign outside ASCII', 'café.example'], ['the same host in punycode', 'xn--caf-dma.example'], ['an underscore', 'under_score.example'],
    ['a dot at the end', 'slotwise.invalid.'], ['a top-level part of one letter', 'slotwise.a'], ['a part of 63 signs', 'a'.repeat(63) + '.example'],
    ['a part of 64 signs', 'a'.repeat(64) + '.example'], ['253 signs', ('a'.repeat(62) + '.').repeat(3) + 'a'.repeat(59) + '.test'],
    ['254 signs', ('a'.repeat(62) + '.').repeat(3) + 'a'.repeat(60) + '.test'], ['two signs', 'a.'],
    ['a hyphen at the start of a part', '-slot.example'],
  ];
  for (const [name, domain] of domains) await create('a domain: ' + name, { name: 'Domain', domain });
  await create('a market in small letters', { name: 'Market', domain: 'market.example', market: 'us' });
  await create('a market of three letters', { name: 'Market', domain: 'market.example', market: 'USA' });
  await create('a language in capitals', { name: 'Language', domain: 'language.example', language: 'EN' });
  await create('a region in small letters', { name: 'Language', domain: 'language.example', language: 'de-de' });
  await create('a member the body may not carry', { name: 'Tenant', domain: 'tenant.example', tenant: 'operator' });
  await bench.step('a body that is a list', asPerson(owner, 'projects', { method: 'POST', raw: '[]' }));
  await bench.step('a body that is no JSON', asPerson(owner, 'projects', { method: 'POST', raw: '{"name":' }));
  await create('the same domain twice is allowed', { name: 'Slotwise again', domain: 'slotwise.invalid' });

  await list('newest first');
  await list('one at a time', '?limit=1');
  await list('the second one', '?limit=1&offset=1');
  for (const [name, query] of [['a limit of 0', '?limit=0'], ['a limit of 201', '?limit=201'], ['a limit that is no number', '?limit=x'],
    ['a negative offset', '?offset=-1'], ['an offset of 2147483647', '?offset=2147483647'], ['an offset of 2147483648', '?offset=2147483648'],
    ['a limit with a sign', '?limit=+5'], ['a limit given twice', '?limit=1&limit=2'], ['a limit of 200', '?limit=200']]) {
    await list(name, query);
  }

  const path = 'projects/' + first.id;
  await bench.step('a project read with a session names its chat workspace', asPerson(owner, path));
  await bench.step('a project of another workspace is not found', asPerson(other, path));
  await bench.step('an id that is no uuid', asPerson(owner, 'projects/not-a-uuid'));
  const capitals = first.id.toUpperCase();
  bench.name(capitals, 'the id of the first project in capitals');
  await bench.step('an id in capitals', asPerson(owner, 'projects/' + capitals));
  await bench.step('an id nobody has', asPerson(owner, 'projects/00000000-0000-4000-8000-000000000000'));

  const link = (await bench.step('the owner invites a viewer', asPerson(owner, 'workspace/invitations', { method: 'POST', body: { role: 'viewer' } }))).json;
  await bench.step('the viewer joins', asPerson(viewer, 'invitations/accept', { method: 'POST', body: { token: link.token } }));
  await list('a viewer lists the projects of the workspace', '', viewer, owner.tenant);
  await bench.step('a viewer reads a project', asPerson(viewer, path, { workspace: owner.tenant }));
  await bench.step('a viewer cannot make a project', asPerson(viewer, 'projects', { method: 'POST', body: { name: 'Viewer', domain: 'viewer.example' }, workspace: owner.tenant }));
  await list('the viewer\'s own workspace has none', '', viewer);
  return first;
}

async function operatorProjects(bench) {
  for (let count = 1; count <= 51; count += 1) {
    await bench.step('an integration key makes project ' + count, withKey('projects', { method: 'POST', body: { name: 'Project ' + count, domain: 'p' + count + '.example' } }));
  }
  await bench.step('50 by default, newest first', withKey('projects'));
  await bench.step('the 51st on the next page', withKey('projects?offset=50'));
  const one = await bench.step('one project', withKey('projects?limit=1'));
  await bench.step('a project read with a key has no chat workspace', withKey('projects/' + one.json[0].id));
}

async function ownership(bench, records) {
  const owner = await bench.person('owner', { email: 'oskar.owner@example.test' });
  const other = await bench.person('other', { email: 'ola.other@example.test' });
  const viewer = await bench.person('viewer', { email: 'vik.viewer@example.test' });
  const project = (await bench.step('a project to prove', asPerson(owner, 'projects', { method: 'POST', body: { name: 'Slotwise', domain: 'slotwise.invalid' } }))).json;
  const path = 'projects/' + project.id + '/ownership';
  const read = (name, person = owner, workspace) => bench.step(name, asPerson(person, path, { workspace }));
  const check = (name, person = owner, workspace) => bench.step(name, asPerson(person, path + '/check', { method: 'POST', workspace }));
  const host = 'slotwise.invalid';

  const first = await read('the first read makes the token');
  const token = first.json.token;
  await read('the token stays');
  await read('another workspace does not find it', other);
  await check('another workspace cannot check it', other);
  await bench.step('an id that is no uuid', asPerson(owner, 'projects/not-a-uuid/ownership'));
  await check('a check with no record and no page');
  await bench.change('the TXT records of ' + host + ' hold another value', () => records.set(host, [['pinler-site-verification=another-value']]));
  await check('a record with another value');
  await bench.change('the TXT records of ' + host + ' hold pinler-site-verification=' + token, () => records.set(host, [['pinler-site-verification=' + token]]));
  await check('the right record proves it');
  bench.later(hour);
  await check('an hour later the date of the first proof stays');
  await read('the read shows the proof');
  await bench.change('the TXT record of ' + host + ' is taken away', () => records.delete(host));
  await check('without the record the proof is gone');
  await bench.change('the TXT record of ' + host + ' comes in two parts', () => records.set(host, [['pinler-site-verification=', token]]));
  await check('a record in two parts proves it again, with a new date');
  await bench.change('the DNS server of ' + host + ' fails', () => records.set(host, Object.assign(new Error('queryTxt ESERVFAIL ' + host), { code: 'ESERVFAIL' })));
  await check('a DNS server that fails');
  const link = (await bench.step('the owner invites a viewer', asPerson(owner, 'workspace/invitations', { method: 'POST', body: { role: 'viewer' } }))).json;
  await bench.step('the viewer joins', asPerson(viewer, 'invitations/accept', { method: 'POST', body: { token: link.token } }));
  await read('a viewer reads the proof', viewer, owner.tenant);
  await check('a viewer cannot check', viewer, owner.tenant);
}

// Dates on the panel are written in the zone of the browser; the golden file takes UTC.
async function inZone(zone, act) {
  const before = process.env.TZ;
  process.env.TZ = zone;
  try {
    return await act();
  } finally {
    if (before === undefined) delete process.env.TZ;
    else process.env.TZ = before;
  }
}

function panelCases() {
  const base = { domain: 'slotwise.invalid', token: 'T0kenOfTwentyFourSigns00', record: { type: 'TXT', host: 'slotwise.invalid',
    value: 'pinler-site-verification=T0kenOfTwentyFourSigns00' }, metaTag: '<meta name="pinler-site-verification" content="T0kenOfTwentyFourSigns00">',
  problems: [] };
  return [
    { ...base, verified: true, method: 'dns', verifiedAt: '2026-03-02T09:00:00.000Z', checkedAt: '2026-03-02T09:00:00.000Z' },
    { ...base, verified: true, method: 'meta', verifiedAt: '2026-12-31T23:59:59.000Z', checkedAt: '2027-01-01T00:00:00.000Z' },
    { ...base, verified: true, method: null, verifiedAt: '2026-03-02T09:00:00.000Z', checkedAt: null },
    { ...base, verified: true, method: 'dns', verifiedAt: null, checkedAt: '2026-03-02T09:00:00.000Z' },
    { ...base, verified: false, method: null, verifiedAt: null, checkedAt: '2026-02-29T09:00:00.000Z',
      problems: ['slotwise.invalid has no TXT record yet.'] },
    { ...base, verified: false, method: null, verifiedAt: null, checkedAt: null },
    { ...base, domain: 'xn--caf-dma.example', verified: false, method: null, verifiedAt: null, checkedAt: null },
  ].map((ownership) => [ownership]);
}

// The token and the host of the old test of the proof.
const proofToken = 'Qm9va2luZ3NBcmVGdWxsMjAyNg';
const proofHost = 'slotwise.example';
const home = 'https://' + proofHost + '/';
const proofFiles = ['packages/providers/src/site-ownership.ts', 'packages/providers/test/site-ownership.test.mjs'];

// A thrown value given as data: `{ type, message, code, cause }`; a `DOMException` takes a `name` in place of a code.
function thrownOf({ type = 'Error', name, message, code, cause }) {
  if (type === 'DOMException') return new DOMException(message, name);
  const Kind = { Error, TypeError, RangeError }[type];
  const error = cause === undefined ? new Kind(message) : new Kind(message, { cause });
  if (code !== undefined) error.code = code;
  return error;
}

// The old function gets stand-ins for DNS and for the web made from typed data, the way its old test gives them: `txt` is
// the list of records or `{ throws }`, `pages` the answer of each address (`status`, `location`, `body`, or `throws`).
// What it asked, in order, is written beside its answer.
function proofOf(checkSiteOwnership, unmadePages) {
  return async (host, token, { txt, pages = {} }) => {
    const asked = [];
    const resolveTxt = async (name) => {
      asked.push({ txt: name });
      if (Array.isArray(txt)) return txt;
      throw thrownOf(txt.throws);
    };
    const readPage = async (url, domain, { accept }) => {
      asked.push({ page: url.href, domain, accept });
      const page = pages[url.href];
      if (!page) {
        unmadePages.push(url.href);
        throw new Error('No page was made up for ' + url.href);
      }
      if (page.throws) throw thrownOf(page.throws);
      const headers = new Headers();
      if (Object.hasOwn(page, 'location')) headers.set('location', page.location);
      return { status: page.status, body: page.body ?? '', headers };
    };
    const answer = await checkSiteOwnership(host, token, { resolveTxt, readPage });
    return { answer, asked };
  };
}

function proofCases() {
  const right = 'pinler-site-verification=' + proofToken;
  const noRecord = { throws: { message: 'queryTxt ENODATA', code: 'ENODATA' } };
  const tag = (token) => '<meta name="pinler-site-verification" content="' + token + '">';
  const withTag = { status: 200, body: '<html><head>' + tag(proofToken) + '</head></html>' };
  const failing = (throws) => [proofHost, proofToken, { txt: noRecord, pages: { [home]: { throws } } }];
  const hops = (count) => {
    const pages = {};
    let address = home;
    for (let hop = 1; hop <= count; hop += 1) {
      const next = home + 'a'.repeat(hop) + '/';
      pages[address] = { status: 302, location: next };
      address = next;
    }
    pages[address] = withTag;
    return [proofHost, proofToken, { txt: noRecord, pages }];
  };
  const page = (answer) => [proofHost, proofToken, { txt: noRecord, pages: { [home]: answer } }];
  return [
    // The cases of the old test, in its order.
    [proofHost, proofToken, { txt: [['v=spf1 -all'], [right.slice(0, 10), right.slice(10)]] }],
    [proofHost, proofToken, { txt: noRecord, pages: { [home]: { status: 301, location: 'https://www.slotwise.example/en/' },
      'https://www.slotwise.example/en/': withTag } }],
    [proofHost, proofToken, { txt: [['pinler-site-verification=another']], pages: { [home]: { status: 200, body: tag('another') } } }],
    [proofHost, proofToken, { txt: { throws: { message: 'timeout', code: 'ETIMEOUT' } }, pages: { [home]: { status: 200, body: tag('another') } } }],
    page({ status: 404 }),
    [proofHost, proofToken, { txt: noRecord, pages: { [home]: { status: 302, location: home + 'a/' }, [home + 'a/']: { status: 302, location: home + 'a/a/' },
      [home + 'a/a/']: { status: 302, location: home + 'a/a/a/' }, [home + 'a/a/a/']: { status: 302, location: home + 'a/a/a/a/' } } }],
    failing({ message: 'getaddrinfo ENOTFOUND slotwise.example', code: 'ENOTFOUND' }),
    failing({ type: 'TypeError', message: 'fetch failed', cause: { code: 'ECONNREFUSED' } }),
    failing({ type: 'DOMException', name: 'TimeoutError', message: 'The operation was aborted due to timeout' }),
    failing({ message: 'The site must resolve exclusively to public internet addresses.' }),
    // The record proves first: the page is not asked even when it holds the tag.
    [proofHost, proofToken, { txt: [[right]], pages: { [home]: withTag } }],
    // Without the record the tag proves.
    page(withTag),
    [proofHost, proofToken, { txt: [['pinler-site-verification=another']], pages: { [home]: withTag } }],
    [proofHost, proofToken, { txt: { throws: { message: 'queryTxt ESERVFAIL', code: 'ESERVFAIL' } }, pages: { [home]: withTag } }],
    // Redirects: one, three, four; relative ones; a redirect status without a place to go.
    hops(1), hops(3), hops(4),
    [proofHost, proofToken, { txt: noRecord, pages: { [home]: { status: 301, location: '/en/' }, [home + 'en/']: withTag } }],
    [proofHost, proofToken, { txt: noRecord, pages: { [home]: { status: 301, location: 'en' }, [home + 'en']: withTag } }],
    [proofHost, proofToken, { txt: noRecord, pages: { [home]: { status: 308, location: 'https://other.example/' }, 'https://other.example/': withTag } }],
    page({ status: 302 }),
    page({ status: 302, location: '' }),
    page({ status: 301, location: 'http://[made-up' }),
    [proofHost, proofToken, { txt: noRecord, pages: { [home]: { status: 300, location: home + 'en/' }, [home + 'en/']: withTag } }],
    [proofHost, proofToken, { txt: noRecord, pages: { [home]: { status: 399, location: home + 'en/' }, [home + 'en/']: withTag } }],
    page({ status: 400, location: home + 'en/' }),
    page({ status: 304 }),
    // Statuses of the page that is read last.
    page({ status: 500 }),
    page({ ...withTag, status: 201 }),
    page({ ...withTag, status: 299 }),
    [proofHost, proofToken, { txt: noRecord, pages: { [home]: { status: 301, location: home + 'en/' }, [home + 'en/']: { status: 404 } } }],
    // A page without this project's token in a tag.
    page({ status: 200, body: '<html><head><title>Slotwise</title></head></html>' }),
    page({ status: 200, body: '' }),
    page({ status: 200, body: '<p>' + proofToken + '</p><meta name="description" content="' + proofToken + '">' }),
    page({ status: 200, body: tag(proofToken.toLowerCase()) }),
    page({ status: 200, body: tag(proofToken.slice(0, -1)) }),
    page({ status: 200, body: tag(proofToken + 'x') }),
    [proofHost, proofToken, { txt: noRecord, pages: { [home]: { status: 301, location: home + 'en/' }, [home + 'en/']: { status: 200, body: tag('another') } } }],
    // A tag that proves in another shape.
    page({ status: 200, body: tag('  ' + proofToken + '  ') }),
    page({ status: 200, body: tag('another') + tag(proofToken) }),
    page({ status: 200, body: '<META CONTENT=' + proofToken + ' NAME=PINLER-SITE-VERIFICATION>' }),
    // Each way a page cannot be read.
    failing({ message: 'getaddrinfo EAI_AGAIN slotwise.example', code: 'EAI_AGAIN' }),
    failing({ message: 'getaddrinfo EAI_NONAME slotwise.example', code: 'EAI_NONAME' }),
    failing({ message: 'queryA ENODATA slotwise.example', code: 'ENODATA' }),
    failing({ type: 'TypeError', message: 'fetch failed', cause: { code: 'ENOTFOUND' } }),
    failing({ type: 'TypeError', message: 'fetch failed' }),
    failing({ type: 'DOMException', name: 'AbortError', message: 'This operation was aborted' }),
    failing({ message: 'Page exceeds the 2 MB collection limit.' }),
    failing({ message: 'read ECONNRESET', code: 'ECONNRESET' }),
    failing({ type: 'RangeError', message: 'Invalid status code' }),
  ];
}

// Pages whose ownership tags the old function reads.
const tagPages = [
  '<head><meta charset="utf-8"><META content=\'one\' NAME="Pinler-Site-Verification"><meta name=pinler-site-verification content=two />'
    + '<meta name="description" content="' + proofToken + '"></head>',
  '',
  '<meta name="pinler-site-verification" content="one">',
  '<meta name=\'pinler-site-verification\' content=\'one\'>',
  '<meta name=pinler-site-verification content=one>',
  '<meta content="one" name="pinler-site-verification">',
  '<META NAME="PINLER-SITE-VERIFICATION" CONTENT="One">',
  '<meta name=" pinler-site-verification " content="  one  ">',
  '<meta name = "pinler-site-verification" content = "one">',
  '<meta name="pinler-site-verification">',
  '<meta name="pinler-site-verification" content="">',
  '<meta name="pinler-site-verification" content="one" content="two">',
  '<meta name="pinler-site-verification" content="one"><meta name="pinler-site-verification" content="two">',
  '<meta data-name="pinler-site-verification" content="one">',
  '<meta property="pinler-site-verification" content="one">',
  '<metadata name="pinler-site-verification" content="one">',
  '<meta\nname="pinler-site-verification"\ncontent="one"\n/>',
  '<!-- <meta name="pinler-site-verification" content="one"> -->',
  '<meta name="pinler-site-verification" content="a>b">',
  '<meta name="pinler-site-verification" content="one/">',
  '<meta name="pinler-site-verification" content=one/>',
  '<meta name="pinler-site-verification" content="jeton-été-験">',
];

const requests = [
  'Audit slotwise.invalid for me', 'How does https://www.Slotwise.example/pricing rank?', 'check http://shop.example.co.uk:8080/a',
  'Why is node.js slow?', 'Read robots.txt please', 'compare a.example and b.example', 'www.example.com.', 'example.com, please',
  'is "quoted.example" fast?', 'site (paren.example) here', 'ends with dot.example.', 'ends with dot.example.!', 'email me at ana@mail.example',
  'no site here', '', '   ', 'localhost:3000', '192.0.2.1', 'sub.sub.deep.example.org', 'UPPER.EXAMPLE', 'a.b', 'name.toolongtopleveldomainxyzabcdefg',
  'name.c0m', 'xn--caf-dma.example', 'café.example', 'hy-phen.example', '-bad.example', 'bad-.example', 'under_score.example',
  'two words.example', 'tab\there.example', 'line\nbreak.example', 'question.example?', 'semi.example;', 'colon.example:', 'apostrophe.example\'s',
  'page.html is broken', 'style.css and app.js', 'data.json from api.example', 'www.www.example.com', ('a'.repeat(63) + '.').repeat(4) + 'com',
  ('a'.repeat(62) + '.').repeat(4) + 'com',
];

export default async function generate(tools) {
  const { records, restore } = standInDns();
  try {
    const bench = await oldApi(tools, { settings: { PINLER_API_KEYS: JSON.stringify({ operator: operatorKey }) } });
    try {
      await projects(bench);
      tools.file('projects.json', bench.file({ from: projectFiles }));
      await operatorProjects(bench);
      tools.file('pages.json', bench.file({ from: projectFiles }));
      await ownership(bench, records);
      tools.file('ownership.json', bench.file({ from: ownershipFiles }));
    } finally {
      await bench.close();
    }
  } finally {
    restore();
  }
  const panel = await tools.old('apps/web/src/lib/ownership.ts');
  await inZone('UTC', () => tools.cases('ownership-sentence', ['apps/web/src/lib/ownership.ts'], panel.ownershipSummary, panelCases()));
  const visitor = await tools.old('apps/web/src/lib/visitor.ts');
  await tools.cases('site-in-request', ['apps/web/src/lib/visitor.ts'], visitor.siteInRequest, requests.map((text) => [text]));
  const proof = await tools.old('packages/providers/dist/site-ownership.js');
  await tools.cases('ownership-tags', proofFiles, proof.ownershipMetaValues, tagPages.map((html) => [html]));
  const unmadePages = [];
  await tools.cases('ownership-proof', proofFiles, proofOf(proof.checkSiteOwnership, unmadePages), proofCases());
  if (unmadePages.length) throw new Error('The old proof asked for pages no case made up: ' + unmadePages.join(', '));
}
