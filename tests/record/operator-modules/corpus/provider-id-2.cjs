// SPDX-License-Identifier: Apache-2.0
// A provider with an id of two signs, the shortest the old loader takes, and an empty name, which it takes too.
const notes = process.env.RECORD_NOTES_FILE;
if (notes) require('node:fs').appendFileSync(notes, 'provider-id-2.cjs\n');
module.exports = {
  version: 1,
  id: 'ab',
  name: '',
  configured: () => true,
  operations: { check: { description: 'Check one made-up thing.', fields: [] } },
  async run() {
    return { observations: [], recommendations: [] };
  },
};
