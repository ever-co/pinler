// SPDX-License-Identifier: Apache-2.0
// A provider whose id has one accented letter, which the old pattern [a-z] refuses.
const notes = process.env.RECORD_NOTES_FILE;
if (notes) require('node:fs').appendFileSync(notes, 'provider-accented-id.cjs\n');
module.exports = {
  version: 1,
  id: 'acmé-rank',
  name: 'Accented id',
  configured: () => true,
  operations: { check: { description: 'Check one made-up thing.', fields: [] } },
  async run() {
    return { observations: [], recommendations: [] };
  },
};
