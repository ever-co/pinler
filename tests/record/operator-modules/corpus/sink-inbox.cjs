// SPDX-License-Identifier: Apache-2.0
// A channel with the reserved id `inbox`.
const notes = process.env.RECORD_NOTES_FILE;
if (notes) require('node:fs').appendFileSync(notes, 'sink-inbox.cjs\n');
module.exports = {
  version: 1,
  capability: 'receive-research-alert',
  id: 'inbox',
  name: 'Another inbox',
  async deliver() {},
};
