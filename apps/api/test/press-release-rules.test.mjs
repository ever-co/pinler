import assert from 'node:assert/strict';
import test from 'node:test';
import { pressReleaseChecks, pressReleaseHash, pressReleaseHtml, pressReleaseMarkdown, pressReleaseText }
  from '../dist/press-releases.js';

const sentence = 'Pg Bridge answers questions about a database from any client without writing to it. ';
const release = { kind: 'version', headline: 'Pg Bridge 2.0 reads replicas', subheading: null, city: 'Lyon',
  releaseDate: '2026-12-15', body: 'Pg Bridge 2.0 is out today.\n\n' + sentence.repeat(16).trim(),
  quotes: [{ text: 'We moved every report to a replica in a day.', speaker: 'Dana Ortiz', role: 'CTO, Example Salons', confirmed: true }],
  evidence: [], about: 'Pg Bridge is an open-source server for PostgreSQL.', contactName: 'Marie Laurent',
  contactEmail: 'press@pg-bridge.example.com' };
const codes = changes => pressReleaseChecks({ ...release, ...changes }).map(check => check.code);

test('a complete release has nothing to fix', () => {
  assert.deepEqual(codes({}), []);
});

test('an empty release says everything an editor would miss', () => {
  const empty = { kind: 'launch', headline: ' ', subheading: null, city: '', releaseDate: null, body: '', quotes: [],
    evidence: [], about: '', contactName: '', contactEmail: null };
  const checks = pressReleaseChecks(empty);
  assert.deepEqual(checks.map(check => check.code),
    ['missing-headline', 'missing-dateline', 'missing-body', 'missing-about', 'missing-contact']);
  assert.ok(checks.every(check => check.severity === 'blocking'));
  assert.equal(checks[1].message, 'Add the city and the release date. A release opens with both.');
  assert.deepEqual(codes({ headline: 'P'.repeat(121) }), ['long-headline']);
  assert.deepEqual(codes({ contactEmail: null }), ['missing-contact']);
});

test('a quote needs a named speaker who agreed to it', () => {
  const quote = release.quotes[0];
  assert.deepEqual(codes({ quotes: [{ ...quote, role: '' }] }), ['quote-without-speaker']);
  assert.deepEqual(codes({ quotes: [{ ...quote, confirmed: false }] }), ['quote-not-confirmed']);
  const loose = release.body + '\n\n"It saved us a whole week of work," one customer said.';
  assert.deepEqual(codes({ body: loose }), ['quote-in-body']);
});

test('money and partnerships need proof, and big claims a source', () => {
  assert.deepEqual(codes({ kind: 'funding' }), ['missing-evidence']);
  assert.deepEqual(codes({ kind: 'partnership', evidence: ['https://example.com/partners'] }), []);
  const claim = { headline: 'Pg Bridge 2.0, the leading database server' };
  const [check] = pressReleaseChecks({ ...release, ...claim });
  assert.deepEqual([check.code, check.severity], ['unsupported-claim', 'warning']);
  assert.match(check.message, /"the leading"/);
  assert.deepEqual(codes({ ...claim, evidence: ['https://example.com/report'] }), []);
  assert.deepEqual(codes({ body: 'Pg Bridge 2.0 is out today, the first release since May.' }), ['body-length', 'unsupported-claim']);
});

test('the approval covers every part of the release', () => {
  const approved = pressReleaseHash(release);
  assert.equal(pressReleaseHash({ ...release }), approved);
  const changes = [{ headline: 'Other' }, { subheading: 'More' }, { city: 'Paris' }, { releaseDate: '2026-12-16' }, { body: 'Other' },
    { quotes: [] }, { evidence: ['https://example.com/'] }, { about: 'Other' }, { contactName: 'Other' }, { contactEmail: null },
    { kind: 'launch' }];
  for (const change of changes) {
    assert.notEqual(pressReleaseHash({ ...release, ...change }), approved, Object.keys(change)[0]);
  }
});

test('the three exports say the same thing and keep the words as typed', () => {
  const text = pressReleaseText({ ...release, body: 'Pg Bridge 2.0 is out.\n\nIt reads replicas.' });
  assert.equal(text, ['Pg Bridge 2.0 reads replicas', 'LYON, December 15, 2026: Pg Bridge 2.0 is out.', 'It reads replicas.',
    '"We moved every report to a replica in a day." (Dana Ortiz, CTO, Example Salons)',
    'About\nPg Bridge is an open-source server for PostgreSQL.',
    'Press contact\nMarie Laurent, press@pg-bridge.example.com'].join('\n\n') + '\n');
  const odd = { ...release, headline: 'Reads <b>*_tables_</b> & views', body: '# Not a heading\n- not a list\n1. not a step', quotes: [] };
  const markdown = pressReleaseMarkdown(odd);
  assert.ok(markdown.startsWith('# Reads \\<b\\>\\*\\_tables\\_\\</b\\> & views\n'));
  assert.ok(markdown.includes('\n\\- not a list\n1\\. not a step\n') || markdown.includes('\n\\- not a list\n\\1. not a step\n'), markdown);
  const html = pressReleaseHtml({ ...odd, about: 'A "quoted" <script>alert(1)</script>' });
  assert.ok(html.startsWith('<h1>Reads &lt;b&gt;*_tables_&lt;/b&gt; &amp; views</h1>\n'));
  assert.ok(html.includes('<br>- not a list<br>'));
  assert.ok(html.includes('&lt;script&gt;alert(1)&lt;/script&gt;'));
  assert.doesNotMatch(html, /<script|<b>/);
});
