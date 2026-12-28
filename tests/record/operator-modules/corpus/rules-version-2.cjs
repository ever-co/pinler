// SPDX-License-Identifier: Apache-2.0
// A page rule of version 2.
const notes = process.env.RECORD_NOTES_FILE;
if (notes) require('node:fs').appendFileSync(notes, 'rules-version-2.cjs\n');
exports.pageRules = [{ version: 2, id: 'acme-next', inspect: () => [] }];
