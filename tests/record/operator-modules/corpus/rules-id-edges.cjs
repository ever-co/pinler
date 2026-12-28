// SPDX-License-Identifier: Apache-2.0
// Rules at the edges the old loader takes: ids of two signs and a page rule id of 100 signs (rules have no upper limit).
const notes = process.env.RECORD_NOTES_FILE;
if (notes) require('node:fs').appendFileSync(notes, 'rules-id-edges.cjs\n');
const finds = () => [];

exports.pageRules = [
  { version: 1, id: 'ab', inspect: finds },
  { version: 1, id: 'p' + 'q'.repeat(99), inspect: finds },
  { version: 1, id: 'acme-off', optIn: false, inspect: finds },
];

exports.recommendationRules = [{ version: 1, id: 'ab', evaluate: () => [] }];
