// SPDX-License-Identifier: Apache-2.0
// A research provider as CommonJS: `module.exports` is the plugin. Made-up values only, nothing leaves the process.
const notes = process.env.RECORD_NOTES_FILE;
if (notes) require('node:fs').appendFileSync(notes, 'provider.cjs\n');
module.exports = {
  version: 1,
  id: 'acme-rank',
  name: 'Acme rank data',
  credentialFields: [
    { name: 'apiKey', label: 'API key', secret: true, required: true },
    { name: 'region', label: 'Region', secret: false },
  ],
  configured: (context) => Boolean(context.credentials?.apiKey) || context.credentials === undefined,
  validateInput(_capability, input) {
    if (input.term !== undefined && typeof input.term !== 'string') throw new Error('Enter the term as text.');
  },
  operations: {
    rank: {
      metered: true,
      metering: 'per-call',
      sampleFields: ['term'],
      description: 'Read made-up ranks for a few terms.',
      fields: [
        { name: 'term', label: 'Term', type: 'text', required: true },
        { name: 'pages', label: 'Pages (1 to 5)', type: 'number', min: 1, max: 5, step: 'any' },
      ],
    },
    lookup: {
      description: 'Look up one made-up value.',
      fields: [{ name: 'kind', label: 'Kind', type: 'select', options: ['first', 'second'] }],
    },
  },
  planMeteredCalls(_capability, input) {
    return Number(input.pages ?? 1);
  },
  async run(capability, input) {
    return { observations: [{ kind: 'acme', label: capability, value: String(input.term ?? '') }], recommendations: [] };
  },
};
