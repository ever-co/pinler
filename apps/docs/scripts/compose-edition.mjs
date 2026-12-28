// SPDX-License-Identifier: Apache-2.0
// Writes the held edition of the docs: `docs/`, then the files of `held/` over it, into `.edition/`.
// A held page with the name of a public page replaces it, and says in `replaces_hash` which public page it was written
// against. When the public page changed since, the build stops, so the correction is carried into the held copy.
//
//   node scripts/compose-edition.mjs
import { createHash } from 'node:crypto';
import { existsSync, mkdirSync, readFileSync, readdirSync, rmSync, writeFileSync } from 'node:fs';
import { dirname, join, relative } from 'node:path';
import { fileURLToPath } from 'node:url';

const app = join(dirname(fileURLToPath(import.meta.url)), '..');
// Files of `held/` that are not pages.
const NOT_PAGES = new Set(['sidebars.cjs', 'img']);
const REPLACES = /^replaces_hash:\s*([0-9a-f]{64})\s*$/m;

export const hashOf = (text) => createHash('sha256').update(text.replaceAll('\r\n', '\n')).digest('hex');

function filesUnder(folder, base = folder) {
  return readdirSync(folder, { withFileTypes: true }).flatMap((entry) => {
    const path = join(folder, entry.name);
    if (entry.isDirectory()) return filesUnder(path, base);
    return [relative(base, path).replaceAll('\\', '/')];
  });
}

const frontMatterOf = (text) => /^---\r?\n([\s\S]*?)\r?\n---/.exec(text)?.[1] ?? '';
const withoutHash = (text) => text.replace(/^replaces_hash:.*\r?\n/m, '');

/** What is wrong with one held page, against the public page of the same name. */
function pageProblem(name, held, publicText) {
  const recorded = REPLACES.exec(frontMatterOf(held))?.[1];
  if (publicText === undefined) {
    return recorded ? `held/${name} records replaces_hash, but docs/${name} does not exist` : null;
  }
  if (!recorded) return `held/${name} replaces docs/${name}; its front matter needs replaces_hash: ${hashOf(publicText)}`;
  if (recorded === hashOf(publicText)) return null;
  return `docs/${name} changed after held/${name} was written; carry the change over, then set replaces_hash: ${hashOf(publicText)}`;
}

/** The pages of the held edition, each with its text, or the problems that stop it. */
export function composeEdition(root = app) {
  const heldFolder = join(root, 'held');
  const publicFolder = join(root, 'docs');
  const pages = new Map(filesUnder(publicFolder).map((name) => [name, readFileSync(join(publicFolder, name), 'utf8')]));
  const problems = [];
  if (!existsSync(heldFolder)) return { pages, problems };
  const heldNames = filesUnder(heldFolder).filter((name) => !NOT_PAGES.has(name.split('/')[0]));
  for (const name of heldNames) {
    const held = readFileSync(join(heldFolder, name), 'utf8');
    const problem = pageProblem(name, held, pages.get(name));
    if (problem) problems.push(problem);
    pages.set(name, withoutHash(held));
  }
  return { pages, problems };
}

export function writeEdition(root = app) {
  const { pages, problems } = composeEdition(root);
  if (problems.length > 0) throw new Error(problems.join('\n'));
  const target = join(root, '.edition');
  rmSync(target, { recursive: true, force: true });
  for (const [name, text] of pages) {
    mkdirSync(dirname(join(target, name)), { recursive: true });
    writeFileSync(join(target, name), text);
  }
  return target;
}

if (process.argv[1] && fileURLToPath(import.meta.url) === process.argv[1]) {
  try {
    console.log(`compose-edition: wrote ${relative(process.cwd(), writeEdition())}`);
  } catch (error) {
    console.error(error.message);
    process.exitCode = 1;
  }
}
