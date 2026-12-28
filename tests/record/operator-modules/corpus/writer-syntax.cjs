// SPDX-License-Identifier: Apache-2.0
// A writing model with a syntax error.
const notes = process.env.RECORD_NOTES_FILE;
if (notes) require('node:fs').appendFileSync(notes, 'writer-syntax.cjs\n');
module.exports = { version: 1, id: 'acme-broken', name: 'Broken' ;
