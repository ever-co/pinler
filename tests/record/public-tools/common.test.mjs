// SPDX-License-Identifier: Apache-2.0
import assert from 'node:assert/strict';
import { test } from 'node:test';
import { Answers, made, matcherOf, namedCases, sha256, shrink } from './common.mjs';

test('made texts are their pieces one after the other', () => {
  assert.equal(made(['a', ['b', 3], { count: 3, before: 'q', between: ',' }, '']), 'abbbq0,q1,q2');
  assert.equal(made([['x', 0]]), '');
});

test('long texts and long lists are written as a digest', () => {
  const long = 'é'.repeat(1001);
  assert.deepEqual(shrink(['short', long]), ['short', { length: 1001, sha256: sha256(long), starts: 'é'.repeat(24), ends: 'é'.repeat(24) }]);
  assert.equal(shrink('x'.repeat(1000)), 'x'.repeat(1000));
  const list = Array.from({ length: 3000 }, (_, index) => 'item ' + index);
  const written = shrink({ name: 'kept', list });
  assert.equal(written.name, 'kept');
  assert.equal(written.list.jsonLength, JSON.stringify(list).length);
  assert.equal(written.list.sha256, sha256(JSON.stringify(list)));
});

test('a digest never cuts a sign of two units in half', () => {
  const text = 'a' + '😀'.repeat(600);
  const written = shrink(text);
  assert.equal(written.starts, 'a' + '😀'.repeat(23));
  assert.equal(written.ends, '😀'.repeat(24));
});

test('half of an emoji is written as its escape, a whole one stays', () => {
  const cut = 'x😀'.slice(0, 2);
  assert.equal(shrink(cut), 'x\\ud83d');
  assert.equal(shrink('😀'.slice(1)), '\\ude00');
  assert.equal(shrink('a😀b'), 'a😀b');
});

test('a case that does not show what its name says stops the generator', async () => {
  const written = [];
  const tools = { file: (name, text) => written.push([name, text]) };
  const double = (value) => value * 2;
  await assert.rejects(namedCases(tools, 'doubles', [], double, [['four is eight', [4], (output) => output === 9]]), /does not show what its name says/);
  const count = await namedCases(tools, 'doubles', [], double, [['four is eight', [4], (output) => output === 8]], undefined, () => ({ asked: ['one'] }));
  assert.equal(count, 1);
  assert.match(written[0][1], /"name":"four is eight","input":\[4\],"output":8,"asked":\["one"\]/);
});

test('a sentence with values in it is found in an answer', () => {
  const answers = new Answers();
  answers.add('first', { issues: [{ message: 'Image 3 must be a full URL, like https://example.com/page.' }] });
  answers.add('second', ['Image 4 must be a full URL, like https://example.com/page.']);
  assert.equal(answers.find(matcherOf(['', ' must be a full URL, like https://example.com/page.'])), 'first');
  assert.equal(answers.find(matcherOf(['Nobody wrote this.'])), null);
});
