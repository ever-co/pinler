// SPDX-License-Identifier: Apache-2.0
// An alert channel as an ES module with `export default`.
import { appendFileSync } from 'node:fs';

const notes = process.env.RECORD_NOTES_FILE;
if (notes) appendFileSync(notes, 'sink.mjs\n');

export default {
  version: 1,
  capability: 'receive-research-alert',
  id: 'acme-pager',
  name: 'Acme pager',
  async deliver() {},
};
