// SPDX-License-Identifier: Apache-2.0
// Writes down which libraries a Rust program of this workspace carries, with the licence files each of them brings.
//
//   node scripts/crate-notices.mjs <package> <target> <directory>
//
// `crates.json` has the shape of the `packages.json` that `image-notices.mjs` writes, and shares its folder `texts/`.
import { execFileSync } from 'node:child_process';
import { createHash } from 'node:crypto';
import { mkdirSync, readFileSync, readdirSync, writeFileSync } from 'node:fs';
import { basename, dirname, join } from 'node:path';

const NOTICE = /^(?:licen[cs]es?|copying|copyright|notices?|unlicense|authors)(?:$|[._ -])/i;

/** Every library `program` is linked with, its own crates left out. `metadata` is the answer of `cargo metadata`. */
export function librariesOf(metadata, program) {
  const packages = new Map(metadata.packages.map((one) => [one.id, one]));
  const links = new Map(metadata.resolve.nodes.map((node) => [node.id, node.deps]));
  const start = metadata.packages.find((one) => one.name === program && one.source === null);
  if (!start) throw Error(`This workspace has no crate ${program}.`);
  const reached = new Set([start.id]);
  for (const id of reached) {
    const linked = links.get(id).filter((link) => link.dep_kinds.some(({ kind }) => kind === null));
    for (const link of linked) reached.add(link.pkg);
  }
  const libraries = [...reached].map((id) => packages.get(id)).filter((one) => one.source !== null);
  return libraries.sort((a, b) => a.name.localeCompare(b.name, 'en') || a.version.localeCompare(b.version, 'en'));
}

/** The entry of a library, in the shape of the entries for npm packages. */
export function entryOf({ name, version, license, source }, notices) {
  return { ecosystem: 'cargo', name, version, license, installedAt: source, notices };
}

/** The licence files of a library: those at the top of its folder, and the one its manifest names. */
export function noticeFiles(names, declared) {
  const found = names.filter((name) => NOTICE.test(name));
  if (declared && !found.includes(declared)) found.push(declared);
  return found.sort();
}

function filesAtTheTop(folder) {
  const entries = readdirSync(folder, { withFileTypes: true });
  return entries.filter((entry) => entry.isFile()).map((entry) => entry.name);
}

function writeInventory(program, target, directory) {
  const texts = join(directory, 'texts');
  mkdirSync(texts, { recursive: true });
  const options = ['metadata', '--format-version', '1', '--locked', '--filter-platform', target];
  const metadata = JSON.parse(execFileSync('cargo', options, { encoding: 'utf8', maxBuffer: 256 * 1024 * 1024 }));

  const keep = (folder, source) => {
    const bytes = readFileSync(join(folder, source));
    const sha256 = createHash('sha256').update(bytes).digest('hex');
    writeFileSync(join(texts, sha256), bytes);
    return { source, sha256, file: `texts/${sha256}` };
  };
  const packages = librariesOf(metadata, program).map((library) => {
    const folder = dirname(library.manifest_path);
    const files = noticeFiles(filesAtTheTop(folder), library.license_file);
    return entryOf(library, files.map((file) => keep(folder, file)));
  });

  const inventory = { format: 1, role: 'server', program, target, packages, bundledNotices: [], runtimeNotices: [] };
  writeFileSync(join(directory, 'crates.json'), `${JSON.stringify(inventory, null, 2)}\n`);
  return packages;
}

if (import.meta.main) {
  const [program, target, directory] = process.argv.slice(2);
  if (!directory) throw Error(`Usage: node scripts/${basename(import.meta.filename)} <package> <target> <directory>`);
  const crates = writeInventory(program, target, directory);
  const bare = crates.filter(({ notices }) => notices.length === 0).map(({ name, version }) => `${name} ${version}`);
  console.info(`${crates.length} libraries, ${bare.length} of them without a licence file: ${bare.join(', ')}`);
}
