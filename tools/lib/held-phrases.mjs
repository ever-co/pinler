// SPDX-License-Identifier: Apache-2.0
// What a public text says although it should not: a phrase of `tools/held-phrases.json`, or a link to a repository a
// reader cannot open. It is given built output, never sources, so nothing can slip in between the two.
import { readFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';

export const LIST = fileURLToPath(new URL('../held-phrases.json', import.meta.url));

export const readHeldPhrases = (file = LIST) => JSON.parse(readFileSync(file, 'utf8'));

const escaped = (text) => text.replace(/[.*+?^${}()|[\]\\]/g, '\\$&');

function rulesOf(list) {
  const phrases = list.phrases.map(({ pattern, flags = '', reason }) => ({ find: new RegExp(pattern, `g${flags}`), reason }));
  const reason = 'A reader without access to this repository finds nothing there.';
  const links = list.privateRepositories.map((address) => ({ find: new RegExp(`${escaped(address)}(?![\\w-])`, 'g'), reason }));
  return [...phrases, ...links];
}

const isAllowed = (allowed, file, phrase) => allowed.some((one) => one.file === file && one.phrase === phrase);

/**
 * The problems of texts, each `{ file, text }`. An allowed use names its file and the phrase as it is written there;
 * one that nobody needs any more is a problem too.
 */
export function heldPhraseProblems(texts, list = readHeldPhrases()) {
  const rules = rulesOf(list);
  const found = texts.flatMap(({ file, text }) =>
    rules.flatMap(({ find, reason }) => [...text.matchAll(find)].map(([phrase]) => ({ file, phrase, reason })))
  );
  const refused = found.filter(({ file, phrase }) => !isAllowed(list.allowed, file, phrase));
  const problems = new Set(refused.map(({ file, phrase, reason }) => `${file} says "${phrase}". ${reason}`));
  const files = new Set(texts.map((one) => one.file));
  const unused = list.allowed.filter(
    (one) => files.has(one.file) && !found.some(({ file, phrase }) => file === one.file && phrase === one.phrase)
  );
  return [...problems, ...unused.map((one) => `${one.file} no longer says "${one.phrase}"; take its line out of the list`)];
}
