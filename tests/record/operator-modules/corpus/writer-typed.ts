// SPDX-License-Identifier: Apache-2.0
// A writing model in TypeScript. Node strips the types, so the old loader took it; nothing promised it.
import { appendFileSync } from 'node:fs';

const notes = process.env.RECORD_NOTES_FILE;
if (notes) appendFileSync(notes, 'writer-typed.ts\n');

interface Reply {
  text: string;
  model: string;
}

export default {
  version: 1,
  id: 'acme-typed',
  name: 'Typed writer',
  credentialFields: [],
  configured: (): boolean => true,
  async complete(): Promise<Reply> {
    return { text: 'Made-up text.', model: 'acme-typed-1' };
  },
};
