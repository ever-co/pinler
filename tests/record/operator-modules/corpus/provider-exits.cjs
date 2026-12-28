// SPDX-License-Identifier: Apache-2.0
// A provider that ends the whole process while it loads.
const notes = process.env.RECORD_NOTES_FILE;
if (notes) require('node:fs').appendFileSync(notes, 'provider-exits.cjs\n');
process.exit(3);
