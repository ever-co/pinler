// SPDX-License-Identifier: Apache-2.0
// A writing model that awaits at its top level: the synchronous load of the old code cannot take it.
import { appendFileSync } from 'node:fs';

const notes = process.env.RECORD_NOTES_FILE;
if (notes) appendFileSync(notes, 'writer-await.mjs\n');

const name = await Promise.resolve('Awaiting writer');

export default {
  version: 1,
  id: 'acme-await',
  name,
  credentialFields: [],
  configured: () => true,
  async complete() {
    return { text: 'Made-up text.' };
  },
};
