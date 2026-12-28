import assert from 'node:assert/strict';
import test from 'node:test';
import { bodyWords, changedQuote, fieldsOf, formatOf, kindOf, pressApproveHint, pressChanges, pressFile, pressName }
  from '../src/lib/press-releases.ts';

const quote = { text: 'We moved every report in a day.', speaker: 'Dana Ortiz', role: 'CTO, Example Salons', confirmed: true };
const release = { id: 'r', state: 'draft', kind: 'version', headline: 'Pg Bridge 2.0 reads replicas', subheading: null, city: 'Lyon',
  releaseDate: null, body: 'Pg Bridge 2.0 is out.', quotes: [quote], evidence: ['https://example.com/notes'], about: 'About us.',
  contactName: 'Marie Laurent', contactEmail: null, checks: [], contentHash: 'a', approved: false, approvedAt: null, revision: 3,
  createdAt: '2026-12-13T10:00:00Z', updatedAt: '2026-12-13T10:00:00Z' };

test('an untouched form sends nothing, and an edit sends only its field', () => {
  const fields = fieldsOf(release);
  assert.deepEqual(pressChanges(release, fields), {});
  assert.deepEqual(pressChanges(release, { ...fields, city: ' Paris ' }), { city: 'Paris' });
  assert.deepEqual(pressChanges({ ...release, subheading: 'Faster', contactEmail: 'press@example.com' }, fields),
    { subheading: null, contactEmail: null });
  assert.deepEqual(pressChanges(release, { ...fields, evidence: ' https://example.com/notes \n\nhttps://example.com/blog' }),
    { evidence: ['https://example.com/notes', 'https://example.com/blog'] });
});

test('a quote started and left empty is not sent', () => {
  const fields = fieldsOf(release);
  const started = { text: ' ', speaker: '', role: '', confirmed: false };
  assert.deepEqual(pressChanges(release, { ...fields, quotes: [quote, started] }), {});
});

test('rewording a quote asks for the speaker\'s agreement again', () => {
  assert.equal(changedQuote(quote, { text: 'We moved two reports.' }).confirmed, false);
  assert.equal(changedQuote(quote, { role: 'Founder' }).confirmed, true);
  assert.equal(changedQuote({ ...quote, confirmed: false }, { confirmed: true }).confirmed, true);
});

test('the approval hint says what is left', () => {
  const check = { code: 'missing-body', severity: 'blocking', message: 'Write the announcement.' };
  assert.equal(pressApproveHint({ checks: [] }, false), null);
  assert.equal(pressApproveHint({ checks: [{ ...check, severity: 'warning' }] }, false), null);
  assert.match(pressApproveHint({ checks: [] }, true), /^Save your edits first/);
  assert.equal(pressApproveHint({ checks: [check] }, false), 'Fix the check marked to fix, then approve.');
  assert.equal(pressApproveHint({ checks: [check, check] }, false), 'Fix the 2 checks marked to fix, then approve.');
});

test('names, files and choices stay readable', () => {
  assert.equal(pressName({ headline: '' }), 'Untitled release');
  assert.deepEqual(pressFile(release, 'markdown'), { name: 'press-release-pg-bridge-2-0-reads-replicas.md',
    mediaType: 'text/markdown;charset=utf-8' });
  assert.equal(pressFile({ headline: '' }, 'html').name, 'press-release-draft.html');
  assert.equal(bodyWords(' One '), '1 word');
  assert.equal(bodyWords('Two  words\nhere'), '3 words');
  assert.equal(kindOf('funding'), 'funding');
  assert.equal(kindOf('merger'), 'other');
  assert.equal(formatOf('pdf'), 'text');
});
