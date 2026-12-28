// SPDX-License-Identifier: Apache-2.0
// A writing model with an id of 65 signs.
const notes = process.env.RECORD_NOTES_FILE;
if (notes) require('node:fs').appendFileSync(notes, 'writer-id-65.cjs\n');
module.exports = {
  version: 1,
  id: 'w' + 'x'.repeat(64),
  name: 'Long id',
  credentialFields: [],
  configured: () => true,
  async complete() {
    return { text: 'Made-up text.' };
  },
};
