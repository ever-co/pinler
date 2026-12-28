// SPDX-License-Identifier: Apache-2.0
import { existsSync, mkdirSync, readdirSync, readFileSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import type { ApiDocument } from './document.ts';
import { generateClient } from './generate.ts';

export interface Client {
  /** The document, from the root of the repository. */
  source: string;
  /** The folder of the generated files, from the root of the repository. */
  folder: string;
  operationModule: string;
}

const command = 'pnpm --filter @ever-pinler/runtime-api-generator generate';

/** The client of the API, one for a module the document does not have yet, and a small one that the tests use. */
export const clients: Client[] = [
  {
    source: 'contracts/openapi/pinler-api.v1.json',
    folder: 'packages/runtime/api-client/src/generated',
    operationModule: '../operation.ts',
  },
  // What the web app expects of this module. It goes when the document of the API has the module.
  {
    source: 'packages/runtime/api-client/src/platform/document.json',
    folder: 'packages/runtime/api-client/src/platform/client',
    operationModule: '../../operation.ts',
  },
  {
    source: 'packages/runtime/api-client/src/audits/document.json',
    folder: 'packages/runtime/api-client/src/audits/client',
    operationModule: '../../operation.ts',
  },
  {
    source: 'packages/runtime/api-client/src/example/document.json',
    folder: 'packages/runtime/api-client/src/example/client',
    operationModule: '../../operation.ts',
  },
];

async function filesFor(root: string, client: Client) {
  const document = JSON.parse(readFileSync(join(root, client.source), 'utf8')) as ApiDocument;
  return generateClient(document, client);
}

/** Writes the client again. Without its document there is nothing to write. */
export async function writeClient(root: string, client: Client): Promise<boolean> {
  if (!existsSync(join(root, client.source))) return false;
  const folder = join(root, client.folder);
  mkdirSync(folder, { recursive: true });
  for (const [name, text] of Object.entries(await filesFor(root, client))) writeFileSync(join(folder, name), text);
  return true;
}

// Git may write other line ends on Windows.
function readText(path: string): string {
  return readFileSync(path, 'utf8').replaceAll('\r\n', '\n');
}

/** What differs between a client and the one its document gives. An empty list means that they fit. */
export async function driftOf(root: string, client: Client): Promise<string[]> {
  const folder = join(root, client.folder);
  const present = existsSync(folder) ? readdirSync(folder) : [];
  const hasDocument = existsSync(join(root, client.source));
  const wanted = hasDocument ? await filesFor(root, client) : {};
  const problems: string[] = [];
  for (const [name, text] of Object.entries(wanted)) {
    const isMissing = !present.includes(name);
    const isOld = !isMissing && readText(join(folder, name)) !== text;
    if (isMissing) problems.push(`${client.folder}/${name} is missing. Run "${command}".`);
    if (isOld) problems.push(`${client.folder}/${name} does not fit ${client.source}. Run "${command}".`);
  }
  for (const name of present) {
    if (!(name in wanted)) problems.push(`${client.folder}/${name} comes from no document.`);
  }
  return problems;
}
