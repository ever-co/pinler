// SPDX-License-Identifier: Apache-2.0
// A writing model as an ES module with `export default`.
import { appendFileSync } from 'node:fs';

const notes = process.env.RECORD_NOTES_FILE;
if (notes) appendFileSync(notes, 'writer.mjs\n');

export default {
  version: 1,
  id: 'acme-writer',
  name: 'Acme writer',
  credentialFields: [
    { name: 'apiKey', label: 'API key', secret: true, required: true },
    { name: 'model', label: 'Model', secret: false },
  ],
  configured: (context) => Boolean(context.credentials?.apiKey),
  async complete() {
    return { text: 'Made-up text.', model: 'acme-writer-2' };
  },
};
