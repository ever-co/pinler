// SPDX-License-Identifier: Apache-2.0
// Looks for anything that reads like a real key in the recorded supplier answers and the golden files of the
// extension points. A key of an old test is written as its mark (`<key:1>`), so a key found here was not marked.
//
//   node tests/record/extensions/key-scan.mjs [folders]
import { readdir, readFile } from 'node:fs/promises';
import { dirname, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

const root = join(dirname(fileURLToPath(import.meta.url)), '../../..');
export const scannedFolders = [join(root, 'tests/standin/suppliers'), join(root, 'tests/golden/extensions')];

// A mark of a recorded key, or a value the stand-in files write as made up on purpose (`made-up-visits-access`).
const isMark = (value) => /^(?:(?:Bearer|Basic) )?(?:base64\()?(?:<[a-z]+:\d+>|made-up-[a-z0-9-]+)/.test(value);

// Shapes of keys of well-known kinds, and long random-looking runs of letters and digits.
const keyShapes = [
  ['a private key', /-----BEGIN [A-Z ]*PRIVATE KEY-----/],
  ['a signed token', /\beyJ[A-Za-z0-9_-]{10,}\.[A-Za-z0-9_-]{10,}\.[A-Za-z0-9_-]{10,}/],
  ['a cloud access key', /\b(?:AKIA|ASIA)[0-9A-Z]{16}\b/],
  ['a provider key prefix', /\b(?:sk-(?:ant-|proj-|live-)?|sk_live_|rk_live_|ghp_|gho_|github_pat_|xox[abpr]-|AIza)[A-Za-z0-9_-]{16,}/],
  ['a random key', /(?<![A-Za-z0-9_/.-])(?=[A-Za-z0-9_-]*\d)(?=[A-Za-z0-9_-]*[a-z])(?=[A-Za-z0-9_-]*[A-Z])[A-Za-z0-9_-]{32,}(?![A-Za-z0-9_/.-])/],
];

// Members whose value is a key wherever they stand.
const keyMembers = /^(authorization|x-api-key|api_key|apikey|api-key|x-goog-api-key|password|client_secret|refresh_token|access_token)$/i;

// A random-looking run is a key only where keys travel: what was sent, the settings and saved credentials. In a result
// the same shape is a digest the old code wrote, such as the scope of a comparison.
const whereKeysTravel = /\.(request|settings|credentials|headers|query|keys)(\.|$)/;

function findingsOf(value, where, found) {
  if (typeof value === 'string') {
    for (const [kind, shape] of keyShapes) {
      const isRandomShape = kind === 'a random key';
      if (isRandomShape && !whereKeysTravel.test(where)) continue;
      const match = shape.exec(value);
      if (match) found.push(where + ': ' + kind + ' (' + match[0].slice(0, 6) + '...)');
    }
    return;
  }
  if (value === null || typeof value !== 'object') return;
  for (const [name, member] of Object.entries(value)) {
    const isKeyValue = keyMembers.test(name) && typeof member === 'string' && member !== '' && !isMark(member);
    if (isKeyValue) found.push(where + '.' + name + ': a key member that holds no mark');
    findingsOf(member, where + '.' + name, found);
  }
}

// Keys inside addresses: `?api_key=...` and the like.
function addressFindings(text, file, found) {
  for (const match of text.matchAll(/[?&](api_key|apikey|key|access_token|token)=([^&"\s]+)/gi)) {
    const value = decodeURIComponent(match[2]);
    if (!isMark(value)) found.push(file + ': the address parameter ' + match[1] + ' holds no mark');
  }
}

export async function scan(folders = scannedFolders) {
  const found = [];
  for (const folder of folders) {
    const entries = (await readdir(folder, { recursive: true })).map((entry) => entry.replaceAll('\\', '/')).sort();
    for (const entry of entries.filter((name) => name.endsWith('.json'))) {
      const file = join(folder, entry);
      const text = await readFile(file, 'utf8');
      addressFindings(text, entry, found);
      findingsOf(JSON.parse(text), entry, found);
    }
  }
  return found;
}

const isEntry = process.argv[1] && resolve(fileURLToPath(import.meta.url)) === resolve(process.argv[1]);
if (isEntry) {
  const folders = process.argv.slice(2);
  const found = await scan(folders.length ? folders.map((folder) => resolve(folder)) : scannedFolders);
  for (const line of found) console.error(line);
  console.info(found.length ? found.length + ' keys found' : 'no key found');
  process.exitCode = found.length ? 1 : 0;
}
