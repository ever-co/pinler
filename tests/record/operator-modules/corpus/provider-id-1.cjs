// SPDX-License-Identifier: Apache-2.0
// A provider with an id of one sign, one below the old limit of 2.
const notes = process.env.RECORD_NOTES_FILE;
if (notes) require('node:fs').appendFileSync(notes, 'provider-id-1.cjs\n');
module.exports = {
  version: 1,
  id: 'a',
  name: 'Short id',
  configured: () => true,
  operations: { check: { description: 'Check one made-up thing.', fields: [] } },
  async run() {
    return { observations: [], recommendations: [] };
  },
};
