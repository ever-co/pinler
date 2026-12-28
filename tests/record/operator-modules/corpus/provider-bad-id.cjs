// SPDX-License-Identifier: Apache-2.0
// A provider whose id has a capital and an underscore.
const notes = process.env.RECORD_NOTES_FILE;
if (notes) require('node:fs').appendFileSync(notes, 'provider-bad-id.cjs\n');
module.exports = {
  version: 1,
  id: 'Acme_Rank',
  name: 'Bad id',
  configured: () => true,
  operations: { check: { description: 'Check one made-up thing.', fields: [] } },
  async run() {
    return { observations: [], recommendations: [] };
  },
};
