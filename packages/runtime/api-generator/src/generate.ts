// SPDX-License-Identifier: Apache-2.0
import openapiTS, { astToString } from 'openapi-typescript';
import { type ApiDocument, type Operation, operationsOf } from './document.ts';

export interface Settings {
  /** Where the document stands, for the first line of every file. */
  source: string;
  /** The module with `operation`, as the generated files import it. */
  operationModule: string;
}

export type GeneratedFiles = Record<string, string>;

const name = /^[A-Za-z_$][\w$]*$/;

function checkedName(value: string): string {
  if (!name.test(value)) throw new Error(`"${value}" cannot be the name of an export.`);
  return value;
}

function head({ source }: Settings): string {
  return `// SPDX-License-Identifier: Apache-2.0\n// Made from ${source}. Change the document, then run "pnpm --filter @ever-pinler/runtime-api-generator generate".\n`;
}

function typeArguments({ id, requestKey }: Operation): string {
  const shape = `operations['${id}']`;
  if (requestKey === 'none') return shape;
  return `${shape}, '${requestKey}'`;
}

function makerOf(operation: Operation): string {
  const { id, method, path, isFile } = operation;
  if (isFile) return `file<operations['${id}']>('${path}')`;
  return `operation<${typeArguments(operation)}>('${method}', '${path}')`;
}

function callOf(operation: Operation): string {
  const { id, summary } = operation;
  const call = `export const ${checkedName(id)} = /* @__PURE__ */ ${makerOf(operation)};\n`;
  if (!summary) return call;
  return `/** ${summary} */\n${call}`;
}

function callsFile(document: ApiDocument, settings: Settings): string {
  const operations = operationsOf(document);
  const makers = operations.some(({ isFile }) => isFile) ? 'file, operation' : 'operation';
  const imports = [
    `import { ${makers} } from '${settings.operationModule}';`,
    `import type { operations } from './schema.ts';`,
  ];
  const calls = operations.map(callOf);
  return `${head(settings)}${imports.join('\n')}\n\n${calls.join('\n')}`;
}

function typesFile(document: ApiDocument, settings: Settings): string {
  const schemas = Object.keys(document.components?.schemas ?? {}).map(checkedName);
  const types = schemas.sort().map((schema) => `export type ${schema} = components['schemas']['${schema}'];\n`);
  return `${head(settings)}import type { components } from './schema.ts';\n\n${types.join('')}`;
}

async function schemaFile(document: ApiDocument, settings: Settings): Promise<string> {
  // A field with a default stays optional: whoever sends it may leave it out. `required` decides, as on the server.
  const tree = await openapiTS(JSON.stringify(document), { alphabetize: true, defaultNonNullable: false });
  return `${head(settings)}${astToString(tree)}`;
}

/** The files of a client: the types of the document, a name for each of them, and one function for each operation. */
export async function generateClient(document: ApiDocument, settings: Settings): Promise<GeneratedFiles> {
  return {
    'calls.ts': callsFile(document, settings),
    'schema.ts': await schemaFile(document, settings),
    'types.ts': typesFile(document, settings),
  };
}
