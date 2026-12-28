// SPDX-License-Identifier: Apache-2.0
// A per-call operation that is not marked metered.
const notes = process.env.RECORD_NOTES_FILE;
if (notes) require('node:fs').appendFileSync(notes, 'provider-per-call-unmetered.cjs\n');
module.exports = {
  version: 1,
  id: 'acme-unmetered',
  name: 'Per call, not metered',
  configured: () => true,
  operations: { check: { metering: 'per-call', description: 'Check one made-up thing.', fields: [] } },
  planMeteredCalls: () => 1,
  async run() {
    return { observations: [], recommendations: [] };
  },
};
