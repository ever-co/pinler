// SPDX-License-Identifier: Apache-2.0
// The host of a site, what belongs to a site, one address per page, and the hosts many products share.
const hosts = [
  'example.com', 'www.example.com', 'WWW.Example.COM', 'www.www.example.com', 'www.com', 'example.com.', 'www.example.com.', 'example.com..',
  'blog.example.com', 'wwwexample.com', 'localhost', 'example', '', ' ', '127.0.0.1', '1.2.3.4', '256.1.1.1', '[::1]', 'exa_mple.com',
  '-example.com', 'example-.com', 'xn--exmple-cua.com', 'exämple.com', 'EXÄMPLE.com', '例え.jp', 'straße.de', 'a'.repeat(63) + '.com',
  'a'.repeat(64) + '.com', 'a.'.repeat(126) + 'co', 'a.'.repeat(130) + 'co', 'example.com:8080', 'user@example.com', 'example .com',
  'ex%61mple.com', '0x7f.1', '2130706433', 'example。com',
];
const addresses = [
  ...hosts, ...hosts.filter(Boolean).map((host) => 'https://' + host + '/'),
  'http://example.com', 'https://example.com/a/', 'https://example.com/a/b/?q=1', 'https://example.com/a/?', 'https://example.com//',
  'https://example.com/#top', 'https://example.com/a#top', 'https://example.com/a?utm_source=x&b=2&utm_Campaign=y', 'https://example.com/a?utm_source=x',
  'https://example.com/a/?utm_source=x', 'https://example.com/?gclid=1&GCLID=2', 'https://example.com/a?ref=x&fbclid=1&mc_cid=2&mc_eid=3&msclkid=4',
  'https://example.com/a?utm_=1&utm_1=2&utmx=3', 'https://example.com/a?b=1&a=2&b=3', 'https://example.com/a?q=a+b%20c&é=ü',
  'https://example.com/a?q=a+b%20c&é=ü&utm_source=x', 'https://user:pass@example.com/a', 'https://example.com:443/a', 'http://example.com:80/a',
  'http://example.com:443/a', 'https://example.com:8443/a', 'https://www.example.com/a', 'https://EXAMPLE.com/A%2fb', 'https://example.com/a/../b',
  'https://example.com/%7Euser', 'https://example.com/ü?ü#ü', 'ftp://example.com/a', 'mailto:a@example.com', 'javascript:alert(1)', 'https://',
  'https:example.com', 'https:/example.com/a', '//example.com/a', 'example.com/a/', 'example.com/a?utm_source=x', 'www.example.com/a', 'example.com///',
  'HTTP://Example.com', 'x-y://example.com', 'https://example.com/a b', ' https://example.com/a ', 'https://exam\nple.com/a', 'https://github.com/acme/pg',
  'https://github.com/', 'https://www.github.com/acme/', 'https://gitlab.com/acme/pg/', 'https://npmjs.com/package/pg', 'https://www.npmjs.com/package/pg',
  'https://pypi.org/project/pg/', 'https://gist.github.com/acme/1', 'https://huggingface.co/acme', 'https://codeberg.org', 'https://bitbucket.org/acme/pg',
  'https://pypi.org', 'not an address',
];
const pairs = [
  ['example.com', 'example.com'], ['blog.example.com', 'example.com'], ['example.com', 'blog.example.com'], ['badexample.com', 'example.com'],
  ['example.com.evil.example', 'example.com'], ['a.b.example.com', 'example.com'], ['Example.com', 'example.com'], ['example.com', 'com'],
  ['', 'example.com'], ['example.com', ''], ['example.com.', ''], ['example.com', '.example.com'],
];
const listingPairs = [
  ['https://salon-directory.example.org/listing/1', 'https://salon-directory.example.org/'], ['https://www.salon.example/1', 'https://salon.example'],
  ['https://shop.salon.example/1', 'https://salon.example'], ['https://salon.example/1', 'https://shop.salon.example'],
  ['http://salon.example/1', 'https://salon.example'], ['https://salon.example/1', 'http://salon.example'], ['salon.example', 'https://salon.example'],
  ['https://salon.example:8443/1', 'https://salon.example'],
];
const links = [
  'https://example.com/a', 'https://blog.example.com/', 'http://example.com', 'https://example.org/', '/relative', 'mailto:a@example.com',
  'https://github.com/acme/pg', 'https://github.com/acme/pg/issues', 'https://github.com/acme/pg-bridge', 'https://www.github.com/Acme/PG',
  'https://github.com/acme', 'https://github.com/acme/pg?tab=readme', 'https://github.com/acme/pg#readme', 'https://github.com/acme/pg.git',
];
const blocked = [['blog.linkfarm.example', ['a.example', 'linkfarm.example']], ['a.example', ['b.a.example']], ['a.example', []]];

const each = (list) => list.map((value) => [value]);

export default async function generate({ old, cases }) {
  const questions = await old('apps/api/dist/buyer-questions.js');
  const prospects = await old('apps/api/dist/prospects.js');
  const handoff = await old('apps/api/dist/submission-handoff.js');
  const contracts = await old('packages/providers/dist/contracts.js');
  const listing = await old('apps/api/dist/listing-reader.js', ['websiteAddress', 'pointsAt']);

  const question = ['apps/api/src/buyer-questions.ts'];
  await cases('competitor-host', question, questions.competitorHost, each(addresses));
  await cases('unique-competitors', question, questions.uniqueCompetitors, each([addresses, ['b.example', 'www.a.example', 'https://a.example/x', 'B.example']]));

  const prospect = ['apps/api/src/prospects.ts'];
  await cases('bare-host', prospect, prospects.bareHost, each(hosts));
  await cases('page-address', prospect, prospects.prospectAddress, each(addresses));
  await cases('imported-address', prospect, prospects.importedAddress, each(addresses));
  await cases('is-site-address', prospect, prospects.isSiteAddress, each(addresses));
  await cases('blocked-by', prospect, prospects.blockedBy, blocked);
  await cases('belongs-to-site', [...prospect, 'packages/providers/src/contracts.ts'], (host, site) => {
    const belongs = prospects.hostMatches(host, site);
    if (contracts.matchesHost(host, site) !== belongs) throw new Error('The two old copies disagree.');
    return belongs;
  }, pairs);

  const submission = ['apps/api/src/submission-handoff.ts'];
  await cases('site-host', submission, handoff.siteHost, each(addresses));
  await cases('on-site', submission, handoff.onSite, listingPairs);
  await cases('project-host', ['packages/providers/src/contracts.ts'], (domain) => contracts.projectHost({ domain }), each(addresses));

  const reader = ['apps/api/src/listing-reader.ts'];
  await cases('website-address', reader, listing.websiteAddress, each(addresses));
  await cases('points-at', reader, listing.pointsAt, links.flatMap((link) => [['example.com'], ['github.com/acme/pg'], []].map((targets) => [link, targets])));
}
