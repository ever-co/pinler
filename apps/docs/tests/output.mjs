// SPDX-License-Identifier: Apache-2.0
// Reads the built public edition: its pages with their addresses, their anchors, their links and their text.
import { existsSync, readFileSync, readdirSync } from 'node:fs';
import { join, relative } from 'node:path';
import { app } from './sidebar.mjs';

export const publicBuild = join(app, 'build');

function htmlFiles(folder) {
  return readdirSync(folder, { withFileTypes: true }).flatMap((entry) => {
    const path = join(folder, entry.name);
    if (entry.isDirectory()) return htmlFiles(path);
    return entry.name.endsWith('.html') ? [path] : [];
  });
}

const ENTITIES = { '&amp;': '&', '&lt;': '<', '&gt;': '>', '&quot;': '"', '&#x27;': "'", '&#39;': "'", '&nbsp;': ' ' };
const decoded = (text) => text.replace(/&(?:amp|lt|gt|quot|nbsp|#x27|#39);/g, (entity) => ENTITIES[entity]);

// The build leaves the quotes of an attribute out where it can.
const valuesOf = (html, name) =>
  [...html.matchAll(new RegExp(`\\s${name}=(?:"([^"]*)"|([^\\s">]+))`, 'g'))].map((found) => decoded(found[1] ?? found[2]));

/** Every page of the build: its address below the root, its ids, its links and what a person reads on it. */
export function builtPages(folder = publicBuild) {
  return htmlFiles(folder).map((path) => {
    const html = readFileSync(path, 'utf8');
    const file = relative(folder, path).replaceAll('\\', '/');
    const seen = html.replace(/<(script|style)\b[\s\S]*?<\/\1>/g, ' ');
    return {
      file,
      address: file.replace(/index\.html$/, ''),
      ids: new Set(valuesOf(seen, 'id')),
      links: valuesOf(seen, 'href'),
      text: decoded(seen.replace(/<[^>]*>/g, ' ')).replace(/\s+/g, ' ')
    };
  });
}

/** Why an address of the docs does not work, or null. It has a closing slash, or names a file, or an anchor of a page. */
export function addressProblem(pages, address, folder = publicBuild) {
  const [path, anchor] = address.replace(/^\//, '').split('#');
  const plain = path.split('?')[0];
  const page = pages.find((one) => one.address === plain);
  if (!page) return existsSync(join(folder, plain)) && plain !== '' ? null : `${address} opens no page`;
  if (anchor && !page.ids.has(decodeURIComponent(anchor))) return `${address} names no place on its page`;
  return null;
}
