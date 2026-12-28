// SPDX-License-Identifier: Apache-2.0
// A provider with a built-in id and a per-call operation without a call estimate: the id is checked before metering.
const notes = process.env.RECORD_NOTES_FILE;
if (notes) require('node:fs').appendFileSync(notes, 'provider-builtin-id-unplanned.cjs\n');
module.exports = {
  version: 1,
  id: 'page-audit',
  name: 'Taken id and no estimate',
  configured: () => true,
  operations: { check: { metered: true, metering: 'per-call', description: 'Check one made-up thing.', fields: [] } },
  async run() {
    return { observations: [], recommendations: [] };
  },
};
