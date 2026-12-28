// SPDX-License-Identifier: Apache-2.0

/** The parts of an OpenAPI document that decide what a call looks like. */
export interface ApiDocument {
  openapi: string;
  info: { title: string; version: string };
  paths: Record<string, Record<string, unknown>>;
  components?: { schemas?: Record<string, unknown>; responses?: Record<string, unknown> };
}

interface Answer {
  $ref?: string;
  content?: Record<string, unknown>;
}

interface ApiOperation {
  operationId?: string;
  summary?: string;
  description?: string;
  responses?: Record<string, Answer>;
  'x-pinler-policy'?: {
    access?: { browser?: boolean };
    request_key?: { on_repeat?: string; required?: boolean };
  };
}

export interface Operation {
  id: string;
  method: string;
  path: string;
  summary: string;
  /** Whether the server does repeated work only once when the call brings a key. */
  requestKey: 'none' | 'optional' | 'required';
  /** Whether the answer is a page or a file. The browser opens it by its address, in a frame or as a download. */
  isFile: boolean;
}

const methods = ['get', 'post', 'put', 'patch', 'delete'];
/** The addresses a browser reaches through the app's own server. */
const apiPath = /^\/v1\//;
const json = 'application/json';

function requestKeyOf(operation: ApiOperation): Operation['requestKey'] {
  const rule = operation['x-pinler-policy']?.request_key;
  if (!rule?.on_repeat || rule.on_repeat === 'none') return 'none';
  if (rule.required) return 'required';
  return 'optional';
}

// The document of the server marks every operation open or closed to a browser. The documents that stand in for a module
// the API does not have yet mark none, and close nothing.
function isOpenToBrowser(operation: ApiOperation): boolean {
  return operation['x-pinler-policy']?.access?.browser !== false;
}

function readAnswer(document: ApiDocument, answer: Answer): Answer {
  const name = answer.$ref?.replace('#/components/responses/', '');
  if (!name) return answer;
  return (document.components?.responses?.[name] ?? {}) as Answer;
}

/** Whether a call can read the answer: JSON, or no body at all. */
function answersJson(document: ApiDocument, operation: ApiOperation): boolean {
  const statuses = Object.keys(operation.responses ?? {}).filter((status) => status.startsWith('2'));
  const answers = statuses.map((status) => readAnswer(document, operation.responses?.[status] ?? {}));
  const isReadable = answers.every(({ content }) => !content || json in content);
  return answers.length > 0 && isReadable;
}

function firstLine(text: string | undefined): string {
  const [line = ''] = (text ?? '').trim().split('\n');
  return line.replaceAll('*/', '* /');
}

function operationsAt(document: ApiDocument, path: string): Operation[] {
  const item = document.paths[path] ?? {};
  const found: Operation[] = [];
  for (const method of methods) {
    const operation = item[method] as ApiOperation | undefined;
    if (!operation || !isOpenToBrowser(operation)) continue;
    const isFile = !answersJson(document, operation);
    if (isFile && method !== 'get') continue;
    if (!operation.operationId) throw new Error(`${method.toUpperCase()} ${path} has no operation id.`);
    found.push({
      id: operation.operationId,
      method: method.toUpperCase(),
      path,
      summary: firstLine(operation.summary ?? operation.description),
      requestKey: requestKeyOf(operation),
      isFile,
    });
  }
  return found;
}

/** Every operation the web app can call or open, by name. One closed to a browser is left out: a page would get a 404. */
export function operationsOf(document: ApiDocument): Operation[] {
  const paths = Object.keys(document.paths).filter((path) => apiPath.test(path));
  const operations = paths.flatMap((path) => operationsAt(document, path));
  return operations.sort((a, b) => a.id.localeCompare(b.id, 'en'));
}
