// SPDX-License-Identifier: Apache-2.0
// One file that is a provider and a writing model at once, named in both settings. The name counts how often the
// file was evaluated, so both lists show that it ran once.
const notes = process.env.RECORD_NOTES_FILE;
if (notes) require('node:fs').appendFileSync(notes, 'provider-and-writer.cjs\n');
globalThis.acmeBothEvaluations = (globalThis.acmeBothEvaluations ?? 0) + 1;

module.exports = {
  version: 1,
  id: 'acme-both',
  name: 'Both kinds, evaluated ' + globalThis.acmeBothEvaluations + ' time(s)',
  credentialFields: [],
  configured: () => true,
  operations: { check: { description: 'Check one made-up thing.', fields: [] } },
  async run() {
    return { observations: [], recommendations: [] };
  },
  async complete() {
    return { text: 'Made-up text.' };
  },
};
