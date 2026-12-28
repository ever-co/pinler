// SPDX-License-Identifier: Apache-2.0
// A writing model as CommonJS.
const notes = process.env.RECORD_NOTES_FILE;
if (notes) require('node:fs').appendFileSync(notes, 'writer.cjs\n');
module.exports = {
  version: 1,
  id: 'acme-scribe',
  name: 'Acme scribe',
  credentialFields: [{ name: 'apiKey', label: 'API key', secret: true, required: true }],
  configured: (context) => Boolean(context.credentials?.apiKey),
  async complete() {
    return { text: 'Made-up text.', model: 'acme-scribe-1' };
  },
};
