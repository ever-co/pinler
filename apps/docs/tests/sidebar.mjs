// SPDX-License-Identifier: Apache-2.0
// The pages of an edition, read from its sidebar, with the address each one is served at.
import { existsSync, readFileSync, readdirSync } from 'node:fs';
import { createRequire } from 'node:module';
import { join, relative } from 'node:path';
import { fileURLToPath } from 'node:url';

const require = createRequire(import.meta.url);
export const app = fileURLToPath(new URL('..', import.meta.url));

/** The ids of the docs a sidebar names, in its order. */
export function idsOf(items) {
  return items.flatMap((item) => {
    if (typeof item === 'string') return [item];
    if (item.type === 'doc') return [item.id];
    if (item.type === 'category') return idsOf(item.items);
    return [];
  });
}

function pageFiles(folder, base = folder) {
  if (!existsSync(folder)) return [];
  return readdirSync(folder, { withFileTypes: true }).flatMap((entry) => {
    const path = join(folder, entry.name);
    if (entry.isDirectory()) return entry.name === 'img' ? [] : pageFiles(path, base);
    return /\.mdx?$/.test(entry.name) ? [relative(base, path).replaceAll('\\', '/')] : [];
  });
}

const idOf = (file) => file.replace(/\.mdx?$/, '');

/** The address of a page below the site root: its `slug`, else its id, with the closing slash. */
function routeOf(text, id) {
  const frontMatter = /^---\r?\n([\s\S]*?)\r?\n---/.exec(text)?.[1] ?? '';
  const slug = /^slug:\s*(\S+)\s*$/m.exec(frontMatter)?.[1];
  const path = slug ?? `/${id}`;
  const trimmed = path.replace(/^\//, '').replace(/\/$/, '');
  return trimmed === '' ? '' : `${trimmed}/`;
}

/** Each page of a folder: its id, its file, and the address it is served at. */
export function pagesIn(folder) {
  return pageFiles(folder).map((file) => {
    const id = idOf(file);
    return { id, file, route: routeOf(readFileSync(join(folder, file), 'utf8'), id) };
  });
}

/** The public edition: the pages of `docs/` and the ids of `sidebars.cjs`. */
export function publicEdition() {
  return { pages: pagesIn(join(app, 'docs')), ids: idsOf(require('../sidebars.cjs').guide) };
}

/** The held edition: `docs/` with `held/` over it, and the ids of `held/sidebars.cjs`. */
export function heldEdition() {
  const held = pagesIn(join(app, 'held'));
  const heldIds = new Set(held.map((page) => page.id));
  const kept = publicEdition().pages.filter((page) => !heldIds.has(page.id));
  return { pages: [...kept, ...held], held, ids: idsOf(require('../held/sidebars.cjs').guide) };
}
