// SPDX-License-Identifier: Apache-2.0
// A channel of version 2.
const notes = process.env.RECORD_NOTES_FILE;
if (notes) require('node:fs').appendFileSync(notes, 'sink-version-2.cjs\n');
module.exports = {
  version: 2,
  capability: 'receive-research-alert',
  id: 'acme-next',
  name: 'Next version',
  async deliver() {},
};
