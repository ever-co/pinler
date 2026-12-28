// SPDX-License-Identifier: Apache-2.0
// A writing model with an id of 64 signs and an empty name, both taken by the old loader.
const notes = process.env.RECORD_NOTES_FILE;
if (notes) require('node:fs').appendFileSync(notes, 'writer-id-64.cjs\n');
module.exports = {
  version: 1,
  id: 'w' + 'x'.repeat(63),
  name: '',
  credentialFields: [],
  configured: () => true,
  async complete() {
    return { text: 'Made-up text.' };
  },
};
