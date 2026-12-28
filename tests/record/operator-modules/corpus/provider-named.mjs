// SPDX-License-Identifier: Apache-2.0
// An ES module with named exports and no `default`: the namespace itself is the provider.
import { appendFileSync } from 'node:fs';

const notes = process.env.RECORD_NOTES_FILE;
if (notes) appendFileSync(notes, 'provider-named.mjs\n');

export const version = 1;
export const id = 'acme-named';
export const name = 'Named exports';
export const operations = { check: { description: 'Check one made-up thing.', fields: [] } };

export function configured() {
  return true;
}

export async function run() {
  return { observations: [], recommendations: [] };
}
