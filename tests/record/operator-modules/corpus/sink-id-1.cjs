// SPDX-License-Identifier: Apache-2.0
// A channel with an id of one sign, which the old loader takes, and a name in Cyrillic.
const notes = process.env.RECORD_NOTES_FILE;
if (notes) require('node:fs').appendFileSync(notes, 'sink-id-1.cjs\n');
module.exports = {
  version: 1,
  capability: 'receive-research-alert',
  id: 'a',
  name: 'Канал оповещений',
  async deliver() {},
};
