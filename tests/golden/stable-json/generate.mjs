// SPDX-License-Identifier: Apache-2.0
// The canonical form approvals and series are hashed over. The input is JSON text, so every way to write a number counts.
import { createHash } from 'node:crypto';

const byHand = [
  '{"b":1,"a":2}', '{"a":{"d":1,"c":[{"z":1,"y":2}]}}', '[3,1,2]', '{}', '[]', 'null', 'true', '"text"', '{"a":null,"b":[null]}',
  // Names that are whole numbers come first, smallest first, whatever the other names are.
  '{"b":1,"10":2,"9":3,"a":4}', '{"1":1,"01":2,"-1":3,"1.5":4,"0":5}', '{"4294967294":1,"4294967295":2,"4294967296":3,"5":4}',
  '{"4294967295":1,"10000000000":2}', '{"4294967294":1,"10000000000":2}',
  // The other names are ordered by UTF-16 units, so a sign outside the basic plane comes before U+FF5E.
  '{"～":1,"😀":2,"é":3,"z":4}', '{"B":1,"a":2,"A":3,"_":4}', '{"a b":1,"a":2,"a-b":3,"":4}', '{"constructor":2,"a":3}',
  // Of two equal names the last value wins.
  '{"a":1,"b":2,"a":3}',
  '1', '1.0', '1e2', '1E+2', '-0', '-0.0', '0.1', '1.50', '0.1e-6', '0.000001', '0.0000001', '123456789012345680000', '1e21',
  '1e-7', '9007199254740993', '5e-324', '1.7976931348623157e308', '0.30000000000000004', '100000000000000000000000',
  '"\\u00e9 é \\u001f \\u007f \\u2028 \\u2029"', '"\\/ \\\\ \\" \\b \\f \\n \\r \\t"', '"<script>&amp;\'"', '"e\\u0301"',
  '{"e\\u0301":1,"é":2}',
];
const names = ['a', 'b', 'B', 'id', 'url', '1', '2', '10', 'é', '😀', 'title', 'sort order', '_x'];
const texts = ['', 'Slotwise', 'Straße', '東京', '😀 ok', 'a "quote"', 'line\nbreak', 'C:\\path', '2026-01-05'];

function randomValue(random, depth) {
  const kind = random.below(depth > 2 ? 5 : 8);
  if (kind === 0) return null;
  if (kind === 1) return random.below(2) === 1;
  if (kind === 2) return random.below(2000) - 1000;
  if (kind === 3) return (random.next() - 0.5) * 10 ** (random.below(30) - 10);
  if (kind === 4) return random.pick(texts);
  const size = random.below(5);
  if (kind === 5) return Array.from({ length: size }, () => randomValue(random, depth + 1));
  return Object.fromEntries(Array.from({ length: size }, () => [random.pick(names), randomValue(random, depth + 1)]));
}

export default async function generate({ old, cases, seeded }) {
  const research = await old('apps/api/dist/research.service.js');
  const destinations = await old('packages/destinations/dist/prepare.js');
  const random = seeded(17);
  const made = Array.from({ length: 150 }, () => JSON.stringify(randomValue(random, 0)));

  function canonical(input) {
    const value = JSON.parse(input);
    const text = research.stableJson(value);
    if (destinations.stableJson(value) !== text) throw new Error('The two old copies disagree.');
    return { text, sha256: createHash('sha256').update(text).digest('hex') };
  }

  const from = ['apps/api/src/research.service.ts', 'packages/destinations/src/prepare.ts'];
  await cases('canonical', from, canonical, [...new Set([...byHand, ...made])].map((input) => [input]));
}
