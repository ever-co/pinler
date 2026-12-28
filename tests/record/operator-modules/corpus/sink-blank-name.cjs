// SPDX-License-Identifier: Apache-2.0
// A channel whose name is blank.
const notes = process.env.RECORD_NOTES_FILE;
if (notes) require('node:fs').appendFileSync(notes, 'sink-blank-name.cjs\n');
module.exports = {
  version: 1,
  capability: 'receive-research-alert',
  id: 'acme-blank',
  name: '   ',
  async deliver() {},
};
