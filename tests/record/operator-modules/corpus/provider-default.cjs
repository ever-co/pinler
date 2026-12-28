// SPDX-License-Identifier: Apache-2.0
// CommonJS with a `default` member: the old loaders take `default` first, so `acme-default` loads and the outer
// object, a whole provider of its own, does not.
const notes = process.env.RECORD_NOTES_FILE;
if (notes) require('node:fs').appendFileSync(notes, 'provider-default.cjs\n');
const plugin = (id, name) => ({
  version: 1,
  id,
  name,
  configured: () => true,
  operations: { check: { description: 'Check one made-up thing.', fields: [] } },
  async run() {
    return { observations: [], recommendations: [] };
  },
});

module.exports = { ...plugin('acme-outer', 'Outer object'), default: plugin('acme-default', 'From default') };
