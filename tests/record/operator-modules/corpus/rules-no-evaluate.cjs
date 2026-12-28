// SPDX-License-Identifier: Apache-2.0
// A recommendation rule without `evaluate`.
const notes = process.env.RECORD_NOTES_FILE;
if (notes) require('node:fs').appendFileSync(notes, 'rules-no-evaluate.cjs\n');
exports.recommendationRules = [{ version: 1, id: 'acme-silent' }];
