// SPDX-License-Identifier: Apache-2.0
// A provider with an empty operation map.
const notes = process.env.RECORD_NOTES_FILE;
if (notes) require('node:fs').appendFileSync(notes, 'provider-no-operations.cjs\n');
module.exports = {
  version: 1,
  id: 'acme-idle',
  name: 'No operations',
  configured: () => true,
  operations: {},
  async run() {
    return { observations: [], recommendations: [] };
  },
};
