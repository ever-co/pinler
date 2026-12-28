// SPDX-License-Identifier: Apache-2.0
// A writing model without `credentialFields`, which a writing model must have and a provider need not.
const notes = process.env.RECORD_NOTES_FILE;
if (notes) require('node:fs').appendFileSync(notes, 'writer-no-credential-fields.cjs\n');
module.exports = {
  version: 1,
  id: 'acme-fieldless',
  name: 'No fields',
  configured: () => true,
  async complete() {
    return { text: 'Made-up text.' };
  },
};
