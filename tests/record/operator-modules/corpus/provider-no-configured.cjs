// SPDX-License-Identifier: Apache-2.0
// A provider without its `configured` member.
const notes = process.env.RECORD_NOTES_FILE;
if (notes) require('node:fs').appendFileSync(notes, 'provider-no-configured.cjs\n');
module.exports = {
  version: 1,
  id: 'acme-unasked',
  name: 'No configured',
  operations: { check: { description: 'Check one made-up thing.', fields: [] } },
  async run() {
    return { observations: [], recommendations: [] };
  },
};
