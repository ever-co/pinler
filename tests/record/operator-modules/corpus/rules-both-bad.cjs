// SPDX-License-Identifier: Apache-2.0
// A bad recommendation rule written before a bad page rule: the page rules of a file are registered first.
const notes = process.env.RECORD_NOTES_FILE;
if (notes) require('node:fs').appendFileSync(notes, 'rules-both-bad.cjs\n');
exports.recommendationRules = [{ version: 1, id: 'acme-silent' }];
exports.pageRules = [{ version: 2, id: 'acme-next', inspect: () => [] }];
