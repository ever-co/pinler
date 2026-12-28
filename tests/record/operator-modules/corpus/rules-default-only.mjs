// SPDX-License-Identifier: Apache-2.0
// A rules module whose arrays sit under `default` only. The old rules loader reads `pageRules` and
// `recommendationRules` of the module itself, so this loads and adds nothing.
import { appendFileSync } from 'node:fs';

const notes = process.env.RECORD_NOTES_FILE;
if (notes) appendFileSync(notes, 'rules-default-only.mjs\n');

export default {
  pageRules: [{ version: 1, id: 'acme-hidden', inspect: () => [] }],
};
