// SPDX-License-Identifier: Apache-2.0
// The places of this computer in a recorded text become marks, so the file is the same on every machine:
// `<old>` the old checkout, `<corpus>` the folder of the made-up modules, `<case>` the temp folder of one start,
// `<corpus from providers dist>` and `<corpus from api dist>` the corpus seen from the two folders the old loaders
// resolve from. Inside a marked path every backslash becomes a slash.
import { join, relative } from 'node:path';
import { pathToFileURL } from 'node:url';

export const corpus = join(import.meta.dirname, 'corpus');

function escaped(text) {
  return text.replace(/[.*+?^${}()|[\]\\]/g, '\\$&');
}

function spellings(path) {
  const forward = path.replaceAll('\\', '/');
  const backward = path.replaceAll('/', '\\');
  return [pathToFileURL(path).href, forward, backward];
}

/** The relative entry from a loader folder of the old code to a corpus file, with slashes. */
export function fromFolder(oldCode, folder, name) {
  return relative(join(oldCode, folder), join(corpus, name)).replaceAll('\\', '/');
}

export function marker(oldCode) {
  const places = [
    ['<corpus from providers dist>', [fromFolder(oldCode, 'packages/providers/dist', '.')]],
    ['<corpus from api dist>', [fromFolder(oldCode, 'apps/api/dist', '.')]],
    ['<corpus>', spellings(corpus)],
    ['<old>', spellings(oldCode)],
  ];
  const rules = places.flatMap(([mark, texts]) => texts.map((text) => [new RegExp(escaped(text), 'gi'), mark]));
  return function marked(text, caseFolder) {
    let result = String(text);
    if (caseFolder) {
      for (const spelling of spellings(caseFolder)) result = result.replace(new RegExp(escaped(spelling), 'gi'), '<case>');
    }
    for (const [pattern, mark] of rules) result = result.replace(pattern, mark);
    return result.replace(/<(old|corpus|case)>[^\s'"]*/g, (path) => path.replaceAll('\\', '/'));
  };
}
