// SPDX-License-Identifier: Apache-2.0
// A provider with a built-in id and version 2: the shape is checked before the id.
const notes = process.env.RECORD_NOTES_FILE;
if (notes) require('node:fs').appendFileSync(notes, 'provider-builtin-id-version-2.cjs\n');
module.exports = {
  version: 2,
  id: 'page-audit',
  name: 'Taken id and version 2',
  configured: () => true,
  operations: { check: { description: 'Check one made-up thing.', fields: [] } },
  async run() {
    return { observations: [], recommendations: [] };
  },
};
