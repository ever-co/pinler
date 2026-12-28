// SPDX-License-Identifier: Apache-2.0
// Made-up questions for the rules of a thread (`apps/api/src/outreach.ts`, the helpers of `outreach.service.ts`, the
// four records of `outreach-notices.ts`, the hours of `placement-tracker.ts` and the filters of the controllers): reply
// requests, when a follow-up is due, the subject, the next steps, the result of a placement read. The old answers only.
import { sourceOf } from './book.mjs';
import { context, draft } from './rules-pitches.mjs';

const outreachFile = 'apps/api/dist/outreach.js';
const serviceFile = 'apps/api/dist/outreach.service.js';
const noticesFile = 'apps/api/dist/outreach-notices.js';
const trackerFile = 'apps/api/dist/placement-tracker.js';
const day = 86_400_000;
const monday = '2026-12-07T09:00:00.000Z';
const at = (offset) => new Date(Date.parse(monday) + offset).toISOString();

const replies = ['Thanks! We charge 80 euros for a do-follow link in the list.', 'Our fee is $150 per sponsored post.',
  'Happy to, if you link back to our guide.', 'We could do a reciprocal link instead.', 'See our Write for us page.',
  'Send us a guest post.', 'Please see our rate card attached.', 'Happy to add you next update.', 'Not for us, sorry.',
  'Write to Sam at sam@salon-notes.example.org, who runs the list now.', 'It costs €80.', 'It costs € 80,50.', 'Price: 99.90 USD',
  '£40 a month', '¥5000', '100 dollars', '1 pound', '20 EUR', 'Our prices are on the site.', 'Pricing is simple.',
  'We send an invoice.', 'Pay by PayPal.', 'There is a payment step.', 'We charge for that.', 'Our rates went up.',
  'my rate is fair', 'the rates of the city', 'We are free of charge.', 'A sponsor helps.', 'Sponsorship is open.',
  'Paid placements only.', 'Paid reviews welcome.', 'Advertorial packages.', 'Advertise with us.', 'Advertising rates apply.',
  'An advertisement slot.', 'Link exchange?', 'We exchange links.', 'Swap links with us.', 'A link swap works.',
  'Backlinks to our site please.', 'Link to us and we list you.', 'Link to our blog first.', 'Guest articles welcome.',
  'Guest blogging is open.', 'Contributor posts are paid: $200.', 'Our fees: $50, a sponsored post and a link back. Write for us!',
  'FEE', 'Fees apply.', '80euros', '80 €', '$ 80', 'Цена 80 евро', '料金は5000円です', 'The feedback was nice.',
  'Coffee is free.', 'We read every guest comment.', ''];

function timingCases() {
  const settings = { days: 5, limit: 2 };
  const waiting = { state: 'sent', followUpsSent: 0, lastOutgoingAt: monday };
  return [
    ['waiting, before the delay', waiting, settings, at(5 * day - 1)],
    ['waiting, exactly at the delay', waiting, settings, at(5 * day)],
    ['waiting, after the delay', waiting, settings, at(6 * day)],
    ['one follow-up sent', { ...waiting, followUpsSent: 1 }, settings, at(9 * day)],
    ['every follow-up sent', { ...waiting, followUpsSent: 2 }, settings, at(9 * day)],
    ['follow-ups off', waiting, { days: 5, limit: 0 }, at(30 * day)],
    ['the shortest delay', waiting, { days: 2, limit: 1 }, at(2 * day)],
    ['the longest delay', waiting, { days: 30, limit: 1 }, at(30 * day - 1)],
    ['answered', { ...waiting, state: 'replied' }, settings, at(9 * day)],
    ['needs you', { ...waiting, state: 'needs-you' }, settings, at(9 * day)],
    ['agreed', { ...waiting, state: 'agreed' }, settings, at(9 * day)],
    ['nothing went out', { ...waiting, lastOutgoingAt: null }, settings, at(9 * day)],
    ['more follow-ups than allowed', { ...waiting, followUpsSent: 3 }, settings, at(9 * day)],
  ];
}

const threadDates = (thread) => ({ ...thread, lastOutgoingAt: thread.lastOutgoingAt && new Date(thread.lastOutgoingAt),
  lastIncomingAt: thread.lastIncomingAt && new Date(thread.lastIncomingAt) });

function latestCases() {
  return [
    [{ lastOutgoingAt: monday, lastIncomingAt: null }, at(day)], [{ lastOutgoingAt: monday, lastIncomingAt: null }, at(-day)],
    [{ lastOutgoingAt: monday, lastIncomingAt: null }, monday], [{ lastOutgoingAt: monday, lastIncomingAt: at(2 * day) }, at(day)],
    [{ lastOutgoingAt: monday, lastIncomingAt: at(2 * day) }, at(2 * day)], [{ lastOutgoingAt: null, lastIncomingAt: null }, monday],
    [{ lastOutgoingAt: null, lastIncomingAt: at(day) }, monday],
  ];
}

const subjects = ['One more app for your list', 'Re: One more app', 'RE : One more app', 're:x', 'Re:', 'Reply about the list',
  '  ', '', '  padded  ', 'x'.repeat(196), 'x'.repeat(197), 'x'.repeat(200), 'Aw: Ihre Liste', 'Ré: votre liste', 'Тема 😀'];

const states = ['sent', 'replied', 'needs-you', 'agreed', 'live', 'removed', 'declined', 'no-answer', 'redirected'];

function placementCases() {
  const pages = [{ state: 'found', mentions: true }, { state: 'found', mentions: false }, { state: 'gone', mentions: false },
    { state: 'unreadable', mentions: false }, { state: 'gone', mentions: true }, { state: 'unreadable', mentions: true }];
  const cases = [];
  for (const state of states) for (const page of pages) cases.push([state, page, 'Chairbook']);
  cases.push(['live', { state: 'found', mentions: false }, 'Шербук «2»']);
  return cases;
}

const recipientName = { recipientName: 'Tomas' };

async function serviceHelpers(tools, book) {
  const service = await tools.old(serviceFile, ['followUpRefusal', 'answerRefusal', 'day', 'later', 'replyView']);
  const from = sourceOf(serviceFile);
  const settings = { days: 5, limit: 2 };
  const waiting = { state: 'sent', followUpsSent: 0, lastOutgoingAt: monday, lastIncomingAt: null };
  const refusal = (thread, chosen, now) => service.followUpRefusal(threadDates(thread), chosen, new Date(now));
  for (const [note, thread, chosen, now] of [
    ['due', waiting, settings, at(5 * day)], ['not due yet, the day is said in UTC', waiting, settings, at(5 * day - 1)],
    ['due late in the evening', { ...waiting, lastOutgoingAt: '2026-12-07T23:30:00.000Z' }, settings, at(day)],
    ...states.map((state) => ['the state ' + state, { ...waiting, state }, settings, at(9 * day)]),
    ['follow-ups off and needs you', { ...waiting, state: 'needs-you' }, { days: 5, limit: 0 }, at(9 * day)],
    ['follow-ups off', waiting, { days: 5, limit: 0 }, at(9 * day)],
    ['every follow-up sent', { ...waiting, followUpsSent: 2 }, settings, at(9 * day)],
    ['every follow-up sent and follow-ups off', { ...waiting, followUpsSent: 2 }, { days: 5, limit: 0 }, at(9 * day)],
    ['nothing went out', { ...waiting, lastOutgoingAt: null }, settings, at(9 * day)],
    ['nothing went out and every follow-up sent', { ...waiting, lastOutgoingAt: null, followUpsSent: 2 }, settings, at(9 * day)],
  ]) {
    await book.run('follow-up-refusal', from, refusal, [thread, chosen, now], { note: note + '; the third value is the clock' });
  }
  for (const state of states) await book.run('answer-refusal', from, service.answerRefusal, [{ state }]);
  const later = (known, next) => service.later(known && new Date(known), new Date(next));
  for (const [known, next] of [[null, monday], [monday, at(day)], [at(day), monday], [monday, monday]]) {
    await book.run('later', from, later, [known, next]);
  }
  for (const moment of [monday, '2026-12-31T23:59:59.999Z', '2027-01-01T00:00:00.000Z']) {
    await book.run('day', from, (value) => service.day(new Date(value)), [moment]);
  }
  const thread = { id: 't-1', prospectId: 'q-1', openingPitchId: 'p-1', recipient: 'editor@salon-notes.example.org',
    recipientName: 'Tomas', state: 'sent', reasons: [], followUpsSent: 1, lastOutgoingAt: monday, lastIncomingAt: null, note: null,
    placementUrl: null, placementCheckedAt: null, placementProblem: null, revision: 2, createdAt: monday, updatedAt: at(day) };
  const rowDates = (row) => ({ ...threadDates(row), placementCheckedAt: row.placementCheckedAt && new Date(row.placementCheckedAt),
    createdAt: new Date(row.createdAt), updatedAt: new Date(row.updatedAt) });
  const label = { address: 'https://salon-notes.example.org/best', host: 'salon-notes.example.org', title: null };
  const opening = { subject: 'One more app', targetUrl: 'https://chairbook.example.com/' };
  const view = (row, now) => service.threadView(rowDates(row), label, opening, settings, new Date(now));
  for (const [row, now] of [[thread, at(9 * day)], [thread, at(day)], [{ ...thread, followUpsSent: 2 }, at(20 * day)],
    [{ ...thread, state: 'live', placementUrl: 'https://salon-notes.example.org/best', placementCheckedAt: at(3 * day),
      placementProblem: 'The page is gone.', lastIncomingAt: at(day), reasons: [{ kind: 'price', found: '$5', message: 'm' }] }, at(4 * day)]]) {
    await book.run('thread-view', from, view, [row, now], { note: 'the second value is the clock' });
  }
  const line = (entry) => service.reportLine({ ...entry, thread: rowDates(entry.thread), sentAt: entry.sentAt && new Date(entry.sentAt) });
  for (const sentAt of [monday, null]) {
    await book.run('report-line', from, line, [{ thread, address: label.address, host: label.host, title: 'Best apps', sentAt }]);
  }
  const reply = { id: 'r-1', threadId: 't-1', text: 'Thanks!', receivedAt: at(day), origin: 'agent', requests: [], createdAt: at(day + 1) };
  await book.run('reply-view', from, (row) => service.replyView({ ...row, receivedAt: new Date(row.receivedAt),
    createdAt: new Date(row.createdAt) }), [reply]);
}

// The four records go through a transaction; a stand-in transaction writes down the run they insert.
async function notices(tools, book) {
  const module = await tools.old(noticesFile);
  const from = sourceOf(noticesFile);
  const recorded = async (record, event) => {
    const inserted = [];
    const chain = { values: (values) => {
      inserted.push(values);
      return { returning: async () => [{ id: 'run-id' }], onConflictDoNothing: async () => undefined };
    } };
    const tx = { insert: () => chain, select: () => ({ from: () => ({ where: async () => [] }) }) };
    await module[record](tx, { ...event, observedAt: new Date(event.observedAt) });
    return inserted;
  };
  const project = { projectId: 'project-1', url: 'https://app.example.test/projects/project-1/mentions', observedAt: monday };
  const requests = [{ kind: 'price', found: '80 euros', message: 'It names a price or a fee ("80 euros").' },
    { kind: 'guest-post', found: 'guest post', message: 'It offers a guest post ("guest post").' }];
  await book.run('outreach-notices', from, (event) => recorded('recordNeedsYou', event),
    [{ ...project, threadId: 'thread-1', replyId: 'reply-1', requests }], { note: 'recordNeedsYou' });
  for (const writer of ['agent', 'pinler']) {
    await book.run('outreach-notices', from, (event) => recorded('recordDraft', event),
      [{ ...project, pitchId: 'pitch-1', revision: 4, purpose: 'follow-up', writer }], { note: 'recordDraft' });
  }
  await book.run('outreach-notices', from, (event) => recorded('recordFoundMention', event),
    [{ ...project, threadId: 'thread-1', url: 'https://salon-notes.example.org/best' }], { note: 'recordFoundMention' });
  for (const problem of ['The page is gone.', null]) {
    await book.run('outreach-notices', from, (event) => recorded('recordLostMention', event),
      [{ ...project, threadId: 'thread-1', url: 'https://salon-notes.example.org/best', problem }], { note: 'recordLostMention' });
  }
  book.add('outreach-notice-names', from, { input: [], output: { outreachReply: module.outreachReply, pitchDraft: module.pitchDraft,
    placementCheck: module.placementCheck }, note: 'the operations of the records' });
}

// `PINLER_PLACEMENT_CHECK_HOURS` read the way the daily read reads it.
async function checkHours(tools, book) {
  const tracker = await tools.old(trackerFile, ['checkHours']);
  const from = sourceOf(trackerFile);
  const read = (value) => {
    const saved = process.env.PINLER_PLACEMENT_CHECK_HOURS;
    if (value === null) delete process.env.PINLER_PLACEMENT_CHECK_HOURS;
    else process.env.PINLER_PLACEMENT_CHECK_HOURS = value;
    try {
      return tracker.checkHours();
    } finally {
      if (saved === undefined) delete process.env.PINLER_PLACEMENT_CHECK_HOURS;
      else process.env.PINLER_PLACEMENT_CHECK_HOURS = saved;
    }
  };
  for (const value of [null, '24', '1.5', '0.25', '0', '-1', 'abc', '', ' 2 ', '1e1', 'Infinity', '0x10', '48h', '1,5']) {
    await book.run('placement-check-hours', from, read, [value], { note: 'the setting, or null when it is not set' });
  }
}

async function filters(tools, book) {
  const outreach = await tools.old('apps/api/dist/outreach.controller.js', ['threadState', 'prospectFilter']);
  const pitches = await tools.old('apps/api/dist/pitches.controller.js', ['pitchState', 'prospectFilter']);
  const values = [undefined, ...states, 'Sent', '', 'open', 'draft', 'approved', 'skipped'];
  const ids = [undefined, '3f2b8c1e-7a4d-4e9b-9c1a-2b3c4d5e6f70', '3F2B8C1E-7A4D-4E9B-9C1A-2B3C4D5E6F70', 'not-an-id', ''];
  const outreachFrom = 'apps/api/src/outreach.controller.ts';
  const pitchesFrom = 'apps/api/src/pitches.controller.ts';
  for (const value of values) {
    const input = value === undefined ? [] : [value];
    await book.run('thread-state-filter', outreachFrom, outreach.threadState, input);
    await book.run('pitch-state-filter', pitchesFrom, pitches.pitchState, input);
  }
  for (const value of ids) {
    const input = value === undefined ? [] : [value];
    await book.run('thread-prospect-filter', outreachFrom, outreach.prospectFilter, input);
    await book.run('pitch-prospect-filter', pitchesFrom, pitches.prospectFilter, input);
  }
}

export async function threadRules(tools, book) {
  const rules = await tools.old(outreachFile);
  const from = sourceOf(outreachFile);
  for (const text of replies) {
    const { output } = await book.run('reply-requests', from, rules.replyRequests, [text]);
    await book.run('state-after-reply', from, rules.stateAfterReply, [output]);
  }
  for (const [thread, receivedAt] of latestCases()) {
    const latest = (value, moment) => rules.replyIsLatest(threadDates(value), new Date(moment));
    await book.run('reply-is-latest', from, latest, [thread, receivedAt], { note: 'the times are read as dates' });
  }
  for (const [note, thread, settings, now] of timingCases()) {
    const clock = { note: note + '; the third value is the clock' };
    await book.run('follow-up-due-at', from, (value, chosen) => rules.followUpDueAt(threadDates(value), chosen), [thread, settings], { note });
    await book.run('follow-up-due', from, (value, chosen, moment) => rules.followUpDue(threadDates(value), chosen, new Date(moment)),
      [thread, settings, now], clock);
    await book.run('reads-as-no-answer', from, (value, chosen, moment) => rules.readsAsNoAnswer(threadDates(value), chosen,
      new Date(moment)), [thread, settings, now], clock);
    await book.run('follow-up-cutoff', from, (chosen, moment) => rules.followUpCutoff(chosen, new Date(moment)), [settings, now], clock);
  }
  for (const subject of subjects) await book.run('reply-subject', from, rules.replySubject, [subject]);
  for (const purpose of ['pitch', 'follow-up', 'answer']) {
    await book.run('check-rules', from, rules.checkRules, [purpose]);
    for (const text of ['Did my note reach you?', 'You wrote "a chain of salons with forty people" and it fits.',
      'We are happy to pay for the placement.', 'See https://chairbook.example.com/ again.']) {
      await book.run('outreach-checks', from, rules.outreachChecks, [draft({ body: text, ...recipientName }), context(), purpose]);
    }
    for (const [pageText, given] of [['Page text.', ['Does it work for two chairs?']], ['Page text.', []], [null, []],
      [null, ['Reply one.', 'Reply two.']], ['', ['Reply.']], ['Page.', ['', 'Second.']]]) {
      await book.run('quote-source', from, rules.quoteSource, [purpose, pageText, given]);
    }
  }
  for (const state of [...states, 'unknown']) await book.run('thread-next-step', from, rules.threadNextStep, [state]);
  for (const input of placementCases()) await book.run('placement-result', from, rules.placementResult, input);
  book.add('thread-limits', from, { input: [], output: { threadStates: rules.threadStates, settableThreadStates: rules.settableThreadStates,
    pitchPurposes: rules.pitchPurposes, replyOrigins: rules.replyOrigins, replyRequestKinds: rules.replyRequestKinds,
    outreachLimits: rules.outreachLimits, followUpDefaults: rules.followUpDefaults, followUpRanges: rules.followUpRanges },
    note: 'the constants of the module' });
  await serviceHelpers(tools, book);
  await notices(tools, book);
  await checkHours(tools, book);
  await filters(tools, book);
}
