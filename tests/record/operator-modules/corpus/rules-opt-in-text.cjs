// SPDX-License-Identifier: Apache-2.0
// A page rule whose `optIn` is text and whose id is bad: `optIn` is checked before the id.
const notes = process.env.RECORD_NOTES_FILE;
if (notes) require('node:fs').appendFileSync(notes, 'rules-opt-in-text.cjs\n');
exports.pageRules = [{ version: 1, id: 'Bad Id', optIn: 'yes', inspect: () => [] }];
