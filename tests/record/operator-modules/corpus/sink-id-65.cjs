// SPDX-License-Identifier: Apache-2.0
// A channel with an id of 65 signs.
const notes = process.env.RECORD_NOTES_FILE;
if (notes) require('node:fs').appendFileSync(notes, 'sink-id-65.cjs\n');
module.exports = {
  version: 1,
  capability: 'receive-research-alert',
  id: 's' + 't'.repeat(64),
  name: 'Long id',
  async deliver() {},
};
