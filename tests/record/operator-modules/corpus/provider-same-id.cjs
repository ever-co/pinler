// SPDX-License-Identifier: Apache-2.0
// A second provider file with the id of provider.cjs.
const notes = process.env.RECORD_NOTES_FILE;
if (notes) require('node:fs').appendFileSync(notes, 'provider-same-id.cjs\n');
module.exports = {
  version: 1,
  id: 'acme-rank',
  name: 'Same id again',
  configured: () => true,
  operations: { check: { description: 'Check one made-up thing.', fields: [] } },
  async run() {
    return { observations: [], recommendations: [] };
  },
};
