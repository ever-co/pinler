// SPDX-License-Identifier: Apache-2.0
// A rules module that exports neither array: it loads and adds nothing.
const notes = process.env.RECORD_NOTES_FILE;
if (notes) require('node:fs').appendFileSync(notes, 'rules-empty.cjs\n');
module.exports = {};
