// SPDX-License-Identifier: Apache-2.0
// A writing model with the id of the built-in one.
const notes = process.env.RECORD_NOTES_FILE;
if (notes) require('node:fs').appendFileSync(notes, 'writer-builtin-id.cjs\n');
module.exports = {
  version: 1,
  id: 'claude',
  name: 'Taken id',
  credentialFields: [],
  configured: () => true,
  async complete() {
    return { text: 'Made-up text.' };
  },
};
