// SPDX-License-Identifier: Apache-2.0
// A writing model of version 2.
const notes = process.env.RECORD_NOTES_FILE;
if (notes) require('node:fs').appendFileSync(notes, 'writer-version-2.cjs\n');
module.exports = {
  version: 2,
  id: 'acme-next',
  name: 'Next version',
  credentialFields: [],
  configured: () => true,
  async complete() {
    return { text: 'Made-up text.' };
  },
};
