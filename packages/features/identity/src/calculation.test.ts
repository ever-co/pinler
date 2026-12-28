// SPDX-License-Identifier: Apache-2.0
import { expect, test } from 'vitest';
import { solveChallenge } from './calculation.ts';

const challenge = `v1.1796000000000.${'a'.repeat(32)}.signature`;

test.each([0, 1, 8, 9])('the proof meets the %i zero bits the server asks for', async (bits) => {
  const proof = await solveChallenge(challenge, bits);
  expect(proof).toMatch(/^[0-9a-z]{1,32}$/);
  const digest = await crypto.subtle.digest('SHA-256', new TextEncoder().encode(`${challenge}:${proof}`));
  const written = [...new Uint8Array(digest)].map((byte) => byte.toString(2).padStart(8, '0')).join('');
  expect(written.slice(0, bits)).toBe('0'.repeat(bits));
});
