// SPDX-License-Identifier: Apache-2.0
import assert from 'node:assert/strict';
import { test } from 'node:test';
import { examplesOf } from './examples.mjs';
import { markBook, writtenIn } from './marks.mjs';

const recordedAt = '2026-12-14T09:00:00.000Z';
const id = (digit) => [8, 4, 4, 4, 12].map((length) => String(digit).repeat(length)).join('-');
const bookWith = (source = '', names = []) => markBook({ isWritten: writtenIn(source), recordedAt, names });

test('a value that comes back keeps its mark, and other values get the next number', () => {
  const book = bookWith();
  assert.equal(book.text('/v1/projects/' + id(1), '/v1/projects/' + id(2)), '/v1/projects/<id:1>');
  assert.deepEqual(book.json({ id: id(3), project: id(1) }, { id: id(4), project: id(2) }), { id: '<id:2>', project: '<id:1>' });
});

test('what both recordings share stays, so the new server has to give it too', () => {
  const book = bookWith();
  const hash = 'b2'.repeat(32);
  assert.deepEqual(book.json({ hash, count: 3, text: 'Saved.' }, { hash, count: 3, text: 'Saved.' }), { hash, count: 3, text: 'Saved.' });
});

test('a date of the day of recording is counted from that day, one the old code writes down stays', () => {
  const book = bookWith('verifiedAt: 2026-12-07');
  assert.equal(book.text('2026-12-07 2026-12-13 2026-12-16T00:00:00.000Z', '2026-12-07 2026-12-13 2026-12-16T00:00:00.000Z'),
    '2026-12-07 <day:-1> <day:+2>T00:00:00.000Z');
});

test('two times share a mark only when they are equal in both recordings', () => {
  const [early, late, other] = ['2026-12-14T09:00:01.000Z', '2026-12-14T09:00:02.000Z', '2026-12-14T09:07:01.000Z'];
  assert.deepEqual(bookWith().json([early, early, early], [other, other, late]), ['<time:1>', '<time:1>', '<time:2>']);
});

test('addresses, keys, secrets and numbers that differ are marked by what they are', () => {
  const key = (letter) => letter.repeat(40);
  const book = bookWith('', [{ name: 'key:alpha', first: key('k'), second: key('m') }]);
  assert.equal(book.text('Bearer ' + key('k'), 'Bearer ' + key('m')), 'Bearer <key:alpha>');
  assert.equal(book.text('http://127.0.0.1:51596/a', 'http://127.0.0.1:60001/a'), '<origin:1>/a');
  assert.equal(book.text('pssr_I4qidViZU0ByGe0TNvG5qi6bq', 'pssr_x9qidViZU0ByGe0TNvG5qi6bZ'), 'pssr_<token:1>');
  assert.deepEqual(book.json([12.5, 'ab'], [13, 'cd']), ['<number:1>', '<text:1>']);
});

test('a list that comes in another order is compared item by item', () => {
  const book = bookWith();
  const first = [{ id: id(1), name: 'No-shows' }, { id: id(2), name: 'Prices' }];
  const second = [{ id: id(4), name: 'Prices' }, { id: id(3), name: 'No-shows' }];
  assert.deepEqual(book.json(first, second), [{ id: '<id:1>', name: 'No-shows' }, { id: '<id:2>', name: 'Prices' }]);
});

const line = (values) => ({ test: 'a case', server: 1, finished: true, status: 200, headers: {}, answerHeaders: {}, ...values });
const recording = (...lines) => [{ recordedAt }, { server: 1, settings: {} }, ...lines.map(line)];
const json = (value) => ({ answerHeaders: { 'content-type': 'application/json' }, answer: Buffer.from(JSON.stringify(value)).toString('base64') });

test('a session is the same mark in the answer that sets it and in the requests that send it', () => {
  const run = (session) => recording(
    { method: 'POST', url: '/in', answerHeaders: { 'set-cookie': 'id=' + session + '; Max-Age=300; Path=/' } },
    { method: 'GET', url: '/me?full=1', headers: { cookie: 'id=' + session, authorization: 'PinlerSession ' + session } });
  const { examples, unmatched } = examplesOf(run('bxQHcgxYpm2J6ZsqFjPSvg5V.%2B90gzfhd%3D'), run('T1zZCjx103CtzUMwKBcG4HF0.x5mx4zoOX%3D'), writtenIn(''));
  assert.deepEqual(unmatched, []);
  assert.deepEqual(examples[0].answer.headers['set-cookie'], ['id=<cookie:1>; Max-Age=300; Path=/']);
  assert.deepEqual(examples[1].request, { method: 'GET', path: '/me', query: 'full=1',
    headers: { authorization: 'PinlerSession <cookie:1>', cookie: 'id=<cookie:1>' } });
});

test('what a waiting test saw by chance is left out, and any other lone exchange is named', () => {
  const poll = (state) => ({ method: 'GET', url: '/runs/' + id(1), ...json({ state }) });
  const first = recording(poll('queued'), poll('queued'), poll('completed'), { method: 'POST', url: '/extra' });
  const second = recording(poll('running'), poll('completed'));
  const { examples, unmatched } = examplesOf(first, second, writtenIn(''));
  assert.deepEqual(examples.map(({ answer }) => answer.body.json.state), ['completed']);
  assert.deepEqual(unmatched.map(({ recording: name, request }) => [name, request.path]), [['first', '/extra']]);
});

test('a request asked at another moment keeps its answer, with the part that depends on the moment marked', () => {
  const runs = (state) => recording({ method: 'GET', url: '/runs', ...json([{ state, name: 'Page audit' }]) });
  const { examples, unmatched } = examplesOf(runs('queued'), runs('running'), writtenIn(''));
  assert.deepEqual(examples[0].answer.body.json, [{ state: '<text:1>', name: 'Page audit' }]);
  assert.deepEqual(unmatched, []);
});
