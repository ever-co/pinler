// SPDX-License-Identifier: Apache-2.0
// Two page rules with one id in the same list.
const notes = process.env.RECORD_NOTES_FILE;
if (notes) require('node:fs').appendFileSync(notes, 'rules-twice.cjs\n');
exports.pageRules = [
  { version: 1, id: 'acme-twice', inspect: () => [] },
  { version: 1, id: 'acme-twice', inspect: () => [] },
];
