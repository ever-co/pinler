// SPDX-License-Identifier: Apache-2.0
// A page rule with an id of one sign, one below the old limit of 2.
const notes = process.env.RECORD_NOTES_FILE;
if (notes) require('node:fs').appendFileSync(notes, 'rules-id-1.cjs\n');
exports.pageRules = [{ version: 1, id: 'a', inspect: () => [] }];
