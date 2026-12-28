// SPDX-License-Identifier: Apache-2.0
// A channel without its capability.
const notes = process.env.RECORD_NOTES_FILE;
if (notes) require('node:fs').appendFileSync(notes, 'sink-no-capability.cjs\n');
module.exports = {
  version: 1,
  id: 'acme-mute',
  name: 'No capability',
  async deliver() {},
};
