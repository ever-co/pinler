// SPDX-License-Identifier: Apache-2.0
// What the old request checks of mentions (`apps/api/src/dto.ts:318-416`, `:445-476`) answer to a body: every limit one
// below, at and one above, in plain letters, accented letters and characters outside the basic plane, the patterns with
// an accented letter, unknown members, `null`, a number for a text, two refusals at once, numbers in each written form,
// and 60 e-mail and web addresses. The body is JSON text, read with `JSON.parse` as the old server's body reader does,
// then sent through the old validation pipe itself.
const dtoFile = 'apps/api/dist/dto.js';
const from = 'apps/api/src/dto.ts';

const id = '3f2b8c1e-7a4d-4e9b-9c1a-2b3c4d5e6f70';
const hash = 'a'.repeat(64);
const wide = '😀';

// A text of `length` characters as the old check counts them, in three forms: plain letters, accented letters (two bytes
// each in UTF-8) and characters outside the basic plane (four bytes in UTF-8, two UTF-16 units).
function texts(length) {
  return [['letters', 'a'.repeat(length)], ['accented letters', 'é'.repeat(length)], ['wide characters', wide.repeat(length)]];
}

const bodies = {
  BuyerQuestionsDto: { revision: 0, questions: ['Which salon app is best?'], competitors: ['rival.example'] },
  SuggestBuyerQuestionsDto: {},
  TrackBuyerQuestionsDto: { providerId: 'answers-one', intervalMinutes: 10080 },
  UpdateProspectDto: { state: 'open' },
  ImportProspectsDto: { addresses: ['https://salon-notes.example.org/best'] },
  OutreachTargetingDto: { revision: 0, skipReasons: [], languages: ['en'] },
  BlockDomainsDto: { domains: ['blocked.example'] },
  OutreachSenderDto: { name: 'Ines Moreau' },
  PreparePitchDto: { prospectId: id },
  UpdatePitchDto: { revision: 1 },
  PitchDraftDto: { revision: 1, subject: 'One more app', body: 'Hello.' },
  WritePitchDto: { writerId: 'model-one' },
  ApprovePitchDto: { contentHash: hash },
  ApprovePitchesDto: { pitches: [{ pitchId: id, contentHash: hash }] },
  PitchSentDto: { contentHash: hash, via: 'mail-app' },
  SkipPitchDto: { reason: 'Not about salons' },
  UpdateOutreachThreadDto: { revision: 1 },
  OutreachReplyDto: { text: 'Thanks!' },
  RedirectOutreachThreadDto: { recipient: 'desk@salon-notes.example.org' },
  FollowUpSettingsDto: { days: 5, limit: 2 },
};

// Text fields with the limits the old check holds them to.
const textLimits = [
  ['BuyerQuestionsDto', 'questions', 1, 300, true], ['BuyerQuestionsDto', 'competitors', 1, 253, true],
  ['UpdateProspectDto', 'skipReason', 1, 300], ['ImportProspectsDto', 'addresses', 1, 2048, true], ['ImportProspectsDto', 'note', 0, 300],
  ['OutreachTargetingDto', 'languages', 2, 3, true], ['BlockDomainsDto', 'domains', 1, 253, true],
  ['OutreachSenderDto', 'name', 1, 120], ['OutreachSenderDto', 'company', 1, 120], ['OutreachSenderDto', 'postalAddress', 1, 300],
  ['OutreachSenderDto', 'optOut', 1, 300], ['PreparePitchDto', 'recipientName', 1, 120], ['UpdatePitchDto', 'recipientName', 1, 120],
  ['UpdatePitchDto', 'subject', 0, 200], ['UpdatePitchDto', 'body', 0, 5000], ['PitchDraftDto', 'subject', 1, 200],
  ['PitchDraftDto', 'body', 1, 5000], ['PitchSentDto', 'note', 1, 300], ['SkipPitchDto', 'reason', 1, 300],
  ['UpdateOutreachThreadDto', 'note', 1, 300], ['OutreachReplyDto', 'text', 1, 20_000], ['RedirectOutreachThreadDto', 'recipientName', 1, 120],
  ['TrackBuyerQuestionsDto', 'providerId', 1, 96],
];

// List fields with how many entries the old check takes.
const listLimits = [
  ['BuyerQuestionsDto', 'questions', 0, 50, (index) => 'Question number ' + index + '?'],
  ['BuyerQuestionsDto', 'competitors', 0, 10, (index) => 'rival' + index + '.example'],
  ['ImportProspectsDto', 'addresses', 1, 200, (index) => 'https://a.example/' + index],
  ['OutreachTargetingDto', 'languages', 0, 20, (index) => String.fromCharCode(97 + (index % 26)) + String.fromCharCode(97 + Math.floor(index / 26))],
  ['BlockDomainsDto', 'domains', 1, 500, (index) => 'site' + index + '.example'],
  ['ApprovePitchesDto', 'pitches', 1, 50, () => ({ pitchId: id, contentHash: hash })],
];

// Whole numbers with their range.
const numberLimits = [
  ['BuyerQuestionsDto', 'revision', 0, null], ['SuggestBuyerQuestionsDto', 'limit', 1, 50],
  ['TrackBuyerQuestionsDto', 'intervalMinutes', 15, 525_600], ['TrackBuyerQuestionsDto', 'revision', 0, null],
  ['OutreachTargetingDto', 'revision', 0, null], ['UpdatePitchDto', 'revision', 1, null], ['PitchDraftDto', 'revision', 1, null],
  ['UpdateOutreachThreadDto', 'revision', 1, null], ['FollowUpSettingsDto', 'days', 2, 30], ['FollowUpSettingsDto', 'limit', 0, 2],
];

const emails = ['desk@salon-notes.example.org', 'Desk@Salon-Notes.Example.Org', '  desk@example.org  ', 'o\'neil+tips@example.org',
  'a.b-c_d@example.org', 'a@b.co', 'a@b.c', 'a@localhost', 'a@192.0.2.1', 'a@[192.0.2.1]', '"quoted name"@example.org',
  'rédaction@exemple.test', 'desk@exämple.test', '用户@例子.测试', 'a..b@example.org', '.a@example.org', 'a.@example.org',
  'a@example..org', 'a@-example.org', 'a@example.org.', 'a b@example.org', 'a@b@example.org', 'example.org', '@example.org',
  'a@', '', 'a'.repeat(64) + '@example.org', 'a'.repeat(65) + '@example.org', 'a@' + 'b'.repeat(63) + '.example',
  'a@' + 'b'.repeat(64) + '.example', 'a+@example.org', 'mailto:a@example.org', 'a@example.org?subject=x', 'a#b@example.org',
  'a,b@example.org', 'a@example.c0m', 'A@EXAMPLE.ORG'];

const webAddresses = ['https://chairbook.example.com/features', 'http://chairbook.example.com/', 'HTTPS://CHAIRBOOK.EXAMPLE.COM/',
  'chairbook.example.com', '//chairbook.example.com/', 'ftp://chairbook.example.com/', 'https://localhost/', 'https://192.0.2.1/',
  'https://[2001:db8::1]/', 'https://chairbook.example.com:8443/x', 'https://user:pw@chairbook.example.com/', 'https://bücher.example/',
  'https://xn--bcher-kva.example/', 'https://chairbook.example.com/a b', 'https://chairbook.example.com/#x', 'https://chair_book.example.com/',
  'https://-chairbook.example.com/', 'https://chairbook', 'https://chairbook.example.com./', 'javascript:alert(1)', '', '  https://a.example/  ',
  'https://a.example/' + 'p'.repeat(2030)];

// Each pattern with an accented letter, since a Rust pattern may read `\w` or a letter class wider than ASCII.
const patterns = [
  ['TrackBuyerQuestionsDto', 'providerId', 'answers-one.v2'], ['TrackBuyerQuestionsDto', 'providerId', 'réponses'],
  ['TrackBuyerQuestionsDto', 'providerId', '-answers'], ['TrackBuyerQuestionsDto', 'providerId', 'Answers'],
  ['TrackBuyerQuestionsDto', 'providerId', 'answers_one'], ['WritePitchDto', 'writerId', 'modèle'],
  ['WritePitchDto', 'writerId', 'model_one'], ['WritePitchDto', 'writerId', '1model'], ['WritePitchDto', 'writerId', 'mo'],
  ['ApprovePitchDto', 'contentHash', 'é' + 'a'.repeat(63)], ['ApprovePitchDto', 'contentHash', 'a'.repeat(63)],
  ['ApprovePitchDto', 'contentHash', 'g'.repeat(64)], ['PitchSentDto', 'contentHash', 'a'.repeat(65)],
  ['OutreachTargetingDto', 'languages', ['é']], ['OutreachTargetingDto', 'languages', ['EN', 'pt-BR']],
];

// Bodies with two faults, to show which refusal the old check gives and in which order.
const twoRefusals = [
  ['PitchDraftDto', { revision: 1, subject: 's'.repeat(201), body: '' }],
  ['PitchDraftDto', { revision: 0, subject: '', body: 'b' }],
  ['BuyerQuestionsDto', { revision: 0, questions: Array.from({ length: 51 }, () => 'q'.repeat(301)), competitors: [] }],
  ['UpdatePitchDto', { revision: 0, unknownMember: true }],
  ['FollowUpSettingsDto', { days: 1, limit: 3 }],
  ['PitchSentDto', { contentHash: 'x', via: 'post' }],
  ['ImportProspectsDto', { addresses: [], note: 'n'.repeat(301) }],
  ['OutreachSenderDto', { name: '', company: 'c'.repeat(121), extra: 1 }],
];

// Bodies as JSON text, so a number stands as it was written (`5.0`, `5e0`, `-0`) and the old reader decides what it is.
const writtenNumbers = [
  ['FollowUpSettingsDto', '{"days":5.0,"limit":2}'], ['FollowUpSettingsDto', '{"days":5e0,"limit":2}'],
  ['FollowUpSettingsDto', '{"days":3e1,"limit":2}'], ['FollowUpSettingsDto', '{"days":3.1e1,"limit":2}'],
  ['FollowUpSettingsDto', '{"days":5,"limit":-0}'], ['FollowUpSettingsDto', '{"days":5,"limit":-0.0}'],
  ['FollowUpSettingsDto', '{"days":5,"limit":2.0000000000000001}'], ['FollowUpSettingsDto', '{"days":30.000000000000004,"limit":2}'],
  ['FollowUpSettingsDto', '{"days":1e400,"limit":2}'], ['FollowUpSettingsDto', '{"days":5,"days":40,"limit":2}'],
  ['FollowUpSettingsDto', '{ "days" : 5 , "limit" : 2 }'], ['SuggestBuyerQuestionsDto', '{"limit":5e1}'],
  ['SuggestBuyerQuestionsDto', '{"limit":50.0}'], ['SuggestBuyerQuestionsDto', '{"limit":-0}'],
  ['TrackBuyerQuestionsDto', '{"providerId":"answers-one","intervalMinutes":1.5e1}'],
  ['TrackBuyerQuestionsDto', '{"providerId":"answers-one","intervalMinutes":5.256e5}'],
  ['PitchDraftDto', '{"revision":1.0,"subject":"s","body":"b"}'],
  ['PitchDraftDto', '{"revision":9007199254740993,"subject":"s","body":"b"}'],
  ['OutreachSenderDto', '{"name":"\\u0049nes"}'], ['OutreachSenderDto', '{"name":"\\ud83d"}'],
  ['OutreachSenderDto', '{"name":"\\ud83d\\ude00"}'], ['OutreachSenderDto', '{"name":"a\\u0000b"}'],
];

const moments = ['2026-06-01T10:00:00Z', '2026-06-01T10:00:00.123+02:00', '2026-06-01T10:00:00', '2026-06-01', '2026-06-01T10:00Z',
  '2026-06-01 10:00:00Z', '2026-02-30T10:00:00Z', '2026-06-01T24:00:00Z', '20260601T100000Z', '2026-W22-1', 'yesterday', ''];

export async function limitRules(tools, book) {
  const dto = await tools.old(dtoFile);
  const check = async (name, sent) => {
    const body = JSON.parse(sent);
    const pipe = dto.validate(dto[name]);
    try {
      const value = JSON.parse(JSON.stringify(await pipe.transform(body, { type: 'body', metatype: dto[name] })));
      // A body the pipe kept as it was read is not written twice, so the long texts stay once in the file.
      const unchanged = JSON.stringify(value) === JSON.stringify(body);
      if (unchanged) return { accepted: 'as sent' };
      return { accepted: value };
    } catch (error) {
      return { status: error.getStatus(), refused: error.getResponse() };
    }
  };
  const run = (name, body, note) => book.run('request-checks', from, check, [name, JSON.stringify(body)], { note });
  const runText = (name, sent, note) => book.run('request-checks', from, check, [name, sent], { note });
  for (const [name, body] of Object.entries(bodies)) await run(name, body, 'a body the check takes');
  for (const [name, field, low, high, list] of textLimits) {
    const lengths = [...new Set([low - 1, low, high, high + 1])].filter((length) => length >= 0);
    for (const length of lengths) {
      for (const [form, text] of texts(length)) {
        const value = list ? [text] : text;
        await run(name, { ...bodies[name], [field]: value }, field + ': ' + length + ' ' + form + ' (limit ' + low + ' to ' + high + ')');
      }
    }
  }
  for (const [name, field, low, high, make] of listLimits) {
    const counts = [...new Set([low - 1, low, high, high + 1])].filter((count) => count >= 0);
    for (const count of counts) {
      const value = Array.from({ length: count }, (_, index) => make(index));
      await run(name, { ...bodies[name], [field]: value }, field + ': ' + count + ' entries (limit ' + low + ' to ' + high + ')');
    }
  }
  for (const [name, field, low, high] of numberLimits) {
    const values = [low - 1, low, ...(high === null ? [2_147_483_647] : [high, high + 1]), low + 0.5, String(low), null];
    for (const value of values) await run(name, { ...bodies[name], [field]: value }, field + ' as ' + JSON.stringify(value));
  }
  for (const [name, body] of Object.entries(bodies)) {
    await run(name, { ...body, unknownMember: true }, 'an unknown member');
    for (const field of Object.keys(body)) {
      await run(name, { ...body, [field]: null }, field + ' as null');
      await run(name, { ...body, [field]: 7 }, field + ' as a number');
    }
  }
  for (const [name, field, value] of [['UpdatePitchDto', 'kind', null], ['UpdatePitchDto', 'subject', null], ['UpdatePitchDto', 'body', null],
    ['UpdatePitchDto', 'targetUrl', null], ['UpdatePitchDto', 'recipient', null], ['UpdatePitchDto', 'recipient', '  '],
    ['UpdateProspectDto', 'state', null], ['UpdateOutreachThreadDto', 'state', null], ['UpdateOutreachThreadDto', 'state', 'redirected'],
    ['UpdateOutreachThreadDto', 'placementUrl', null], ['UpdateOutreachThreadDto', 'note', '  '], ['OutreachSenderDto', 'company', '  '],
    ['OutreachSenderDto', 'name', '  '], ['SkipPitchDto', 'reason', '   '], ['UpdateProspectDto', 'skipReason', '  '],
    ['OutreachReplyDto', 'origin', 'pinler'], ['PitchSentDto', 'via', 'post'], ['OutreachTargetingDto', 'skipReasons', ['leaves-you-out']],
    ['OutreachTargetingDto', 'skipReasons', ['cited', 'imported', 'link-gap', 'ranking-list']], ['ApprovePitchesDto', 'pitches', ['text']],
    ['WritePitchDto', 'writerId', 'A-model'], ['WritePitchDto', 'writerId', 'm'], ['WritePitchDto', 'writerId', 'm'.repeat(64)],
    ['WritePitchDto', 'writerId', 'm'.repeat(65)], ['ApprovePitchDto', 'contentHash', 'A'.repeat(64)],
    ['PreparePitchDto', 'prospectId', id.toUpperCase()], ['PreparePitchDto', 'kind', 'guest-post']]) {
    await run(name, { ...bodies[name], [field]: value }, field + ' as ' + JSON.stringify(value));
  }
  for (const address of emails) {
    await run('PreparePitchDto', { ...bodies.PreparePitchDto, recipient: address }, 'an e-mail address');
  }
  for (const address of webAddresses) {
    await run('PreparePitchDto', { ...bodies.PreparePitchDto, targetUrl: address }, 'a web address');
    await run('UpdateOutreachThreadDto', { ...bodies.UpdateOutreachThreadDto, placementUrl: address }, 'a web address');
  }
  for (const moment of moments) await run('OutreachReplyDto', { ...bodies.OutreachReplyDto, receivedAt: moment }, 'a date and time');
  for (const body of [null, [], 'text', 7]) await run('PitchDraftDto', body, 'a body that is no object');
  for (const [name, field, value] of patterns) {
    await run(name, { ...bodies[name], [field]: value }, field + ' against its pattern');
  }
  for (const [name, body] of twoRefusals) await run(name, body, 'two refusals at once');
  for (const [name, sent] of writtenNumbers) await runText(name, sent, 'a number or text as it was written');
}
