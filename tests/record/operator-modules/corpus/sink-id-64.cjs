// SPDX-License-Identifier: Apache-2.0
// A channel with an id of 64 signs, the longest the old loader takes.
const notes = process.env.RECORD_NOTES_FILE;
if (notes) require('node:fs').appendFileSync(notes, 'sink-id-64.cjs\n');
module.exports = {
  version: 1,
  capability: 'receive-research-alert',
  id: 's' + 't'.repeat(63),
  name: 'Longest id',
  async deliver() {},
};
