import assert from 'node:assert/strict';
import { test } from 'node:test';
import {
  checkRules, followUpCutoff, followUpDue, followUpDueAt, outreachChecks, placementResult, quoteSource, readsAsNoAnswer, replyIsLatest, replyRequests,
  replySubject, stateAfterReply, threadNextStep, threadStates,
} from '../dist/outreach.js';
import { defaultOptOut, footerText } from '../dist/pitches.js';

const day = 24 * 60 * 60 * 1000;
const monday = new Date('2026-12-07T09:00:00Z');
const settings = { days: 5, limit: 2 };
const sender = { name: 'Marie Laurent', company: 'Slotwise', postalAddress: '1 Example Street, Springfield',
  optOut: defaultOptOut };
const pageText = 'The 9 best salon booking apps for 2026. We tested each app with a small salon team of four people.';
const context = (change = {}) => ({ ownHosts: ['slotwise.example.com'], prospectHost: 'blog.example.org', pageText,
  profileText: 'Slotwise books salon appointments and sends reminders.', sender, consentRegion: null, ...change });
const draft = (body) => ({ to: 'editor@blog.example.org', subject: 'Re: A tenth app for your list', body,
  footer: footerText(sender), targetUrl: 'https://slotwise.example.com/' });
const kinds = (text) => replyRequests(text).map(request => request.kind);
const codes = (checks) => checks.map(check => check.code);

test('a reply asking for money, a paid placement, a link back or a guest post needs the person', () => {
  const priced = replyRequests('Thanks! We charge 80 euros for a do-follow link in the list.');
  assert.deepEqual(priced.map(request => [request.kind, request.found]), [['price', '80 euros']]);
  assert.equal(priced[0].message, 'It names a price or a fee ("80 euros").');
  assert.deepEqual(kinds('Our fee is $150 per sponsored post.'), ['price', 'paid-placement']);
  assert.deepEqual(kinds('Happy to, if you link back to our guide.'), ['link-exchange']);
  assert.deepEqual(kinds('We could do a reciprocal link instead.'), ['link-exchange']);
  assert.deepEqual(kinds('We do not add tools, but see our Write for us page.'), ['guest-post']);
  assert.deepEqual(kinds('Send us a guest post and we will review it.'), ['guest-post']);
  assert.deepEqual(kinds('Please see our rate card attached.'), ['price']);
  assert.equal(stateAfterReply(priced), 'needs-you');
});

test('an ordinary reply asks for nothing and moves the thread to replied', () => {
  for (const text of ['Happy to add you next update.', 'Thanks, we will look at it next month.',
    'Not for us, sorry.', 'Write to Sam at sam@blog.example.org, who runs the list now.']) {
    assert.deepEqual(replyRequests(text), [], text);
  }
  assert.equal(stateAfterReply([]), 'replied');
});

test('only a reply as recent as the last message changes who wrote last', () => {
  const thread = { lastOutgoingAt: monday, lastIncomingAt: null };
  assert.equal(replyIsLatest(thread, new Date(monday.getTime() + day)), true);
  assert.equal(replyIsLatest(thread, new Date(monday.getTime() - day)), false);
  const answered = { lastOutgoingAt: monday, lastIncomingAt: new Date(monday.getTime() + 2 * day) };
  assert.equal(replyIsLatest(answered, new Date(monday.getTime() + day)), false);
  assert.equal(replyIsLatest({ lastOutgoingAt: null, lastIncomingAt: null }, monday), true);
});

test('a follow-up is due once the delay passed, only while the thread waits and under the limit', () => {
  const waiting = { state: 'sent', followUpsSent: 0, lastOutgoingAt: monday };
  assert.equal(followUpDueAt(waiting, settings).toISOString(), '2026-12-12T09:00:00.000Z');
  assert.equal(followUpDue(waiting, settings, new Date(monday.getTime() + 4 * day)), false);
  assert.equal(followUpDue(waiting, settings, new Date(monday.getTime() + 5 * day)), true);
  const twice = { ...waiting, followUpsSent: 2 };
  assert.equal(followUpDueAt(twice, settings), null);
  assert.equal(followUpDue({ ...waiting, followUpsSent: 1 }, settings, new Date(monday.getTime() + 6 * day)), true);
  assert.equal(followUpDue(waiting, { days: 5, limit: 0 }, new Date(monday.getTime() + 30 * day)), false);
  assert.equal(followUpDueAt({ ...waiting, state: 'replied' }, settings), null);
  assert.equal(followUpDueAt({ ...waiting, lastOutgoingAt: null }, settings), null);
  assert.equal(followUpCutoff(settings, new Date(monday.getTime() + 5 * day)).toISOString(), monday.toISOString());
});

test('after the last follow-up and one more delay the thread reads as no answer', () => {
  const done = { state: 'sent', followUpsSent: 2, lastOutgoingAt: monday };
  assert.equal(readsAsNoAnswer(done, settings, new Date(monday.getTime() + 4 * day)), false);
  assert.equal(readsAsNoAnswer(done, settings, new Date(monday.getTime() + 5 * day)), true);
  assert.equal(readsAsNoAnswer({ ...done, followUpsSent: 1 }, settings, new Date(monday.getTime() + 9 * day)), false);
  assert.equal(readsAsNoAnswer({ ...done, state: 'agreed' }, settings, new Date(monday.getTime() + 9 * day)), false);
});

test('follow-ups and answers keep the subject with one Re:', () => {
  assert.equal(replySubject('A tenth app for your list'), 'Re: A tenth app for your list');
  assert.equal(replySubject('Re: A tenth app'), 'Re: A tenth app');
  assert.equal(replySubject('RE : A tenth app'), 'RE : A tenth app');
  assert.equal(replySubject('  '), '');
  assert.equal(replySubject('x'.repeat(200)).length, 200);
});

test('follow-ups and answers need no link to the project, and quotes are still checked', () => {
  assert.deepEqual(checkRules('pitch'), { ownLink: true });
  assert.deepEqual(checkRules('follow-up'), { ownLink: false });
  assert.deepEqual(checkRules('answer'), { ownLink: false });
  const nudge = draft('Hi Dana, did my note about Slotwise reach you? Happy to answer any question.');
  assert.deepEqual(codes(outreachChecks(nudge, context(), 'follow-up')), []);
  assert.deepEqual(codes(outreachChecks(nudge, context(), 'pitch')), ['no-own-link']);
  const quoting = draft('You wrote "a huge salon chain of forty people" and Slotwise fits.');
  assert.deepEqual(codes(outreachChecks(quoting, context(), 'answer')), ['quote-not-on-page']);
  const paying = draft('We are happy to pay for the placement.');
  assert.deepEqual(codes(outreachChecks(paying, context(), 'answer')), ['payment-offer']);
});

test('an answer may quote the page or the replies it answers', () => {
  const replies = ['Does it work for a salon with two chairs only?'];
  assert.equal(quoteSource('pitch', pageText, replies), pageText);
  assert.equal(quoteSource('follow-up', pageText, replies), pageText);
  assert.equal(quoteSource('answer', pageText, []), pageText);
  assert.equal(quoteSource('answer', null, []), null);
  const source = quoteSource('answer', null, replies);
  const answer = draft('You asked "does it work for a salon with two chairs" and it does.');
  assert.deepEqual(codes(outreachChecks(answer, context({ pageText: source }), 'answer')), []);
  assert.match(quoteSource('answer', pageText, replies), /small salon team[\s\S]*two chairs/);
});

test('every state names the next step to take', () => {
  for (const state of threadStates) assert.ok(threadNextStep(state).endsWith('.'), state);
  assert.match(threadNextStep('sent'), /follow-up/);
  assert.match(threadNextStep('needs-you'), /mail app/);
});

test('a placement page that names the product makes the thread live, and losing it makes it removed', () => {
  const named = { state: 'found', mentions: true };
  const unnamed = { state: 'found', mentions: false };
  const gone = { state: 'gone', mentions: false };
  const unreadable = { state: 'unreadable', mentions: false };
  assert.deepEqual(placementResult('agreed', named, 'Slotwise'), { state: 'live', problem: null });
  assert.deepEqual(placementResult('agreed', unnamed, 'Slotwise'),
    { state: 'agreed', problem: 'The page does not mention Slotwise.' });
  assert.deepEqual(placementResult('live', unnamed, 'Slotwise'),
    { state: 'removed', problem: 'The page does not mention Slotwise.' });
  assert.deepEqual(placementResult('live', gone, 'Slotwise'), { state: 'removed', problem: 'The page is gone.' });
  assert.deepEqual(placementResult('removed', named, 'Slotwise'), { state: 'live', problem: null });
  const unread = placementResult('live', unreadable, 'Slotwise');
  assert.equal(unread.state, 'live');
  assert.match(unread.problem, /could not read/);
});
