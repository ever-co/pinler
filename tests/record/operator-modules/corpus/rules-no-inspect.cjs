// SPDX-License-Identifier: Apache-2.0
// A page rule without `inspect`, an `optIn` that is no boolean and a bad id: the function is checked first.
const notes = process.env.RECORD_NOTES_FILE;
if (notes) require('node:fs').appendFileSync(notes, 'rules-no-inspect.cjs\n');
exports.pageRules = [{ version: 1, id: 'Bad Id', optIn: 'yes' }];
