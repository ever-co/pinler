// SPDX-License-Identifier: Apache-2.0
// A provider with the id of the built-in page audit.
const notes = process.env.RECORD_NOTES_FILE;
if (notes) require('node:fs').appendFileSync(notes, 'provider-builtin-id.cjs\n');
module.exports = {
  version: 1,
  id: 'page-audit',
  name: 'Taken id',
  configured: () => true,
  operations: { check: { description: 'Check one made-up thing.', fields: [] } },
  async run() {
    return { observations: [], recommendations: [] };
  },
};
