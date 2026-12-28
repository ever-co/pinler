// SPDX-License-Identifier: Apache-2.0
// A page rule with the id of a built-in page rule.
const notes = process.env.RECORD_NOTES_FILE;
if (notes) require('node:fs').appendFileSync(notes, 'rules-builtin-id.cjs\n');
exports.pageRules = [{ version: 1, id: 'answer-structure', inspect: () => [] }];
