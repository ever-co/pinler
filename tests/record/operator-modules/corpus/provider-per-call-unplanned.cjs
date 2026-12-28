// SPDX-License-Identifier: Apache-2.0
// A metered per-call operation without `planMeteredCalls`.
const notes = process.env.RECORD_NOTES_FILE;
if (notes) require('node:fs').appendFileSync(notes, 'provider-per-call-unplanned.cjs\n');
module.exports = {
  version: 1,
  id: 'acme-unplanned',
  name: 'Per call, no estimate',
  configured: () => true,
  operations: { check: { metered: true, metering: 'per-call', description: 'Check one made-up thing.', fields: [] } },
  async run() {
    return { observations: [], recommendations: [] };
  },
};
