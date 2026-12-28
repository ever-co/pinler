// SPDX-License-Identifier: Apache-2.0
// Rules as CommonJS: one page rule and one recommendation rule.
const notes = process.env.RECORD_NOTES_FILE;
if (notes) require('node:fs').appendFileSync(notes, 'rules.cjs\n');
exports.pageRules = [{
  version: 1,
  id: 'acme-title',
  inspect(page) {
    const titled = /<title>[^<]+<\/title>/i.test(page.html);
    return [{ observation: { kind: 'acme', label: 'Title present', value: Number(titled) } }];
  },
}];

exports.recommendationRules = [{
  version: 1,
  id: 'acme-follow-up',
  evaluate() {
    return [];
  },
}];
