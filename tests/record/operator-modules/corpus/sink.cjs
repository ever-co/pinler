// SPDX-License-Identifier: Apache-2.0
// An alert channel as CommonJS.
const notes = process.env.RECORD_NOTES_FILE;
if (notes) require('node:fs').appendFileSync(notes, 'sink.cjs\n');
module.exports = {
  version: 1,
  capability: 'receive-research-alert',
  id: 'acme-sink',
  name: 'Acme channel',
  async deliver() {},
};
