// SPDX-License-Identifier: Apache-2.0
// A provider with an id of 65 signs, one above the old limit of 64.
const notes = process.env.RECORD_NOTES_FILE;
if (notes) require('node:fs').appendFileSync(notes, 'provider-id-65.cjs\n');
module.exports = {
  version: 1,
  id: 'a' + 'b'.repeat(64),
  name: 'Long id',
  configured: () => true,
  operations: { check: { description: 'Check one made-up thing.', fields: [] } },
  async run() {
    return { observations: [], recommendations: [] };
  },
};
