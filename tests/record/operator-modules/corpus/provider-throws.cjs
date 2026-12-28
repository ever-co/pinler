// SPDX-License-Identifier: Apache-2.0
// A provider that throws while it loads, with a sentence of its own.
const notes = process.env.RECORD_NOTES_FILE;
if (notes) require('node:fs').appendFileSync(notes, 'provider-throws.cjs\n');
throw new Error('The acme settings file was not found: réglages.json');
