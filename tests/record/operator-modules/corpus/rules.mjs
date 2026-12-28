// SPDX-License-Identifier: Apache-2.0
// Rules as an ES module with the two named arrays. `acme-headings` stands in both lists, which the old loaders allow
// because they are two lists; `acme-language` runs only when chosen.
import { appendFileSync } from 'node:fs';

const notes = process.env.RECORD_NOTES_FILE;
if (notes) appendFileSync(notes, 'rules.mjs\n');

export const pageRules = [
  {
    version: 1,
    id: 'acme-headings',
    inspect(page) {
      return [{ observation: { kind: 'acme', label: 'Headings', value: (page.html.match(/<h2\b/gi) ?? []).length } }];
    },
  },
  {
    version: 1,
    id: 'acme-language',
    optIn: true,
    inspect(page) {
      return [{ observation: { kind: 'acme', label: 'Language declared', value: Number(/<html\b[^>]*\blang=/i.test(page.html)) } }];
    },
  },
];

export const recommendationRules = [{
  version: 1,
  id: 'acme-headings',
  evaluate() {
    return [];
  },
}];
