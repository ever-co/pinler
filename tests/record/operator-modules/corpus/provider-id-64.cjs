// SPDX-License-Identifier: Apache-2.0
// A provider with an id of 64 signs, the longest the old loader takes.
const notes = process.env.RECORD_NOTES_FILE;
if (notes) require('node:fs').appendFileSync(notes, 'provider-id-64.cjs\n');
module.exports = {
  version: 1,
  id: 'a' + 'b'.repeat(63),
  name: 'Longest id',
  configured: () => true,
  operations: { check: { description: 'Check one made-up thing.', fields: [] } },
  async run() {
    return { observations: [], recommendations: [] };
  },
};
