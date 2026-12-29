// SPDX-License-Identifier: Apache-2.0
// Part of this file and not fetched later: without a connection nothing can be fetched any more.
import sentences from './texts/en.ts';

/** A value the server did not take. */
export interface FieldProblem {
  /** The name of the field. */
  path: string;
  message: string;
}

interface Details {
  code?: string;
  problems?: readonly FieldProblem[];
  cause?: unknown;
}

/** A refusal or a failed call. `status` is 0 when no answer came. The message is ready to be shown. */
export class ApiError extends Error {
  readonly status: number;
  /** The server's word for the reason, such as `module_off`. */
  readonly code: string | undefined;
  /** What is wrong with single fields of a form. */
  readonly problems: readonly FieldProblem[];
  constructor(message: string, status: number, { code, problems = [], cause }: Details = {}) {
    super(message, { cause });
    this.name = 'ApiError';
    this.status = status;
    this.code = code;
    this.problems = problems;
  }
}

export interface Call {
  method?: 'GET' | 'POST' | 'PUT' | 'PATCH' | 'DELETE';
  body?: unknown;
  /** Sent as `Idempotency-Key`, so a repeated click does the work once. */
  requestKey?: string;
  signal?: AbortSignal;
  /** What the answer may be, when it is not JSON. */
  accept?: string;
}

const apiBase = '/api/v1/';
const pageSize = 100;

function codeOf(value: unknown): string | undefined {
  if (!value || typeof value !== 'object') return undefined;
  const { code } = value as { code?: unknown };
  return typeof code === 'string' ? code : undefined;
}

function isFieldProblem(value: unknown): value is FieldProblem {
  if (!value || typeof value !== 'object') return false;
  const { path, message } = value as Partial<Record<keyof FieldProblem, unknown>>;
  return typeof path === 'string' && typeof message === 'string';
}

function problemsOf(value: unknown): FieldProblem[] {
  if (!value || typeof value !== 'object') return [];
  const { errors } = value as { errors?: unknown };
  if (!Array.isArray(errors)) return [];
  return errors.filter(isFieldProblem);
}

function describeRefusal(value: unknown): string {
  if (!value || typeof value !== 'object') return sentences.refused;
  const { message, detail } = value as { message?: unknown; detail?: unknown };
  const reason = message ?? detail;
  if (typeof reason === 'string') return reason;
  if (Array.isArray(reason)) return reason.join('. ');
  return sentences.refused;
}

let openedIn: string | undefined;

/**
 * Says which workspace the app was opened in. Every call names it from then on, and the server refuses one that would
 * reach another workspace, because another tab of this browser has chosen it since.
 */
export function openInWorkspace(name: string | undefined) {
  openedIn = name;
}

async function send(address: string, { method = 'GET', body, requestKey, signal, accept }: Call): Promise<Response> {
  const headers: Record<string, string> = { 'Content-Type': 'application/json' };
  if (requestKey) headers['Idempotency-Key'] = requestKey;
  if (accept) headers.Accept = accept;
  if (openedIn) headers['X-Pinler-Page-Workspace'] = openedIn;
  const init: RequestInit = { method, headers, credentials: 'same-origin', cache: 'no-store' };
  if (signal) init.signal = signal;
  if (body !== undefined) init.body = JSON.stringify(body);
  try {
    return await fetch(address, init);
  } catch (cause) {
    if (signal?.aborted) throw cause;
    throw new ApiError(sentences.noAnswer, 0, { cause });
  }
}

/** Something an answer can say that concerns the whole app. */
function createNews() {
  const listeners = new Set<() => void>();
  function tell() {
    for (const listener of listeners) listener();
  }
  function listen(listener: () => void): () => void {
    listeners.add(listener);
    return () => listeners.delete(listener);
  }
  return { tell, listen };
}

const signedOut = 401;
const moduleOff = 'module_off';
const workspaceChanged = 'workspace_changed';
const notAMember = 'not_a_member';
const sessionEnd = createNews();
const moduleEnd = createNews();
const workspaceChange = createNews();
const workspaceReturn = createNews();
const membershipEnd = createNews();

/** Calls `listener` whenever an answer says that there is no session any more. Returns how to stop that. */
export const whenSessionEnds = sessionEnd.listen;
/** Calls `listener` whenever a module refuses because it is switched off. Returns how to stop that. */
export const whenModuleIsOff = moduleEnd.listen;
/** Calls `listener` whenever a call is refused because this browser works in another workspace than the page. */
export const whenWorkspaceChanges = workspaceChange.listen;
/** Calls `listener` when the server takes calls of this page again, because another tab went back to its workspace. */
export const whenWorkspaceReturns = workspaceReturn.listen;
/** Calls `listener` whenever a call is refused because the person is no longer in this workspace. */
export const whenMembershipEnds = membershipEnd.listen;

/** Whether the server refused this page because the browser works in another workspace. */
let isElsewhere = false;

/** Notes, before a call to the API, that the page was refused. What the call says to that is up to its answer. */
function noteReturn(address: string): () => void {
  if (!isElsewhere || !address.startsWith(apiBase)) return () => undefined;
  return () => {
    isElsewhere = false;
    workspaceReturn.tell();
  };
}

const unreadable = Symbol('unreadable');

async function readJson(response: Response): Promise<unknown> {
  const text = await response.text();
  if (!text) return null;
  try {
    return JSON.parse(text);
  } catch {
    return unreadable;
  }
}

/** The error of a refusal, after telling the app what concerns all of it. */
function refusalOf(address: string, response: Response, value: unknown): ApiError {
  const code = codeOf(value);
  const isOfApi = address.startsWith(apiBase);
  if (response.status === signedOut) sessionEnd.tell();
  if (code === moduleOff) moduleEnd.tell();
  if (code === workspaceChanged) {
    isElsewhere = true;
    workspaceChange.tell();
  }
  // The choice of a workspace is refused with this word too, and says nothing about the one that is open.
  if (code === notAMember && isOfApi) membershipEnd.tell();
  return new ApiError(describeRefusal(value), response.status, { code, problems: problemsOf(value) });
}

/** One call to this app's own server, with the session cookie the browser holds. */
export async function call<Answer>(address: string, settings: Call = {}): Promise<Answer> {
  const isTaken = noteReturn(address);
  const response = await send(address, settings);
  const value = await readJson(response);
  if (!response.ok) throw refusalOf(address, response, value);
  isTaken();
  if (value === unreadable) throw new ApiError(sentences.notReadable, response.status);
  return value as Answer;
}

/**
 * One call to the API whose answer is an event stream: `onText` gets its text as it comes. A refusal is thrown as `call`
 * throws it. `path` starts after `/api/v1/`.
 */
export async function streamApi(path: string, settings: Call, onText: (text: string) => void): Promise<void> {
  const address = apiBase + path;
  const isTaken = noteReturn(address);
  const response = await send(address, { ...settings, accept: 'text/event-stream' });
  if (!response.ok || !response.body) throw refusalOf(address, response, await readJson(response));
  isTaken();
  const reader = response.body.pipeThrough(new TextDecoderStream()).getReader();
  for (;;) {
    const { done, value } = await reader.read();
    if (done) return;
    onText(value);
  }
}

/** One call to the API. `path` starts after `/api/v1/`. */
export function callApi<Answer>(path: string, settings?: Call): Promise<Answer> {
  return call<Answer>(apiBase + path, settings);
}

export interface Page {
  limit: number;
  offset: number;
}

/** A list read to its end. `readPage` reads one page of it. */
export async function readAll<Item>(readPage: (page: Page) => Promise<Item[]>): Promise<Item[]> {
  const items: Item[] = [];
  for (let offset = 0; ; offset += pageSize) {
    const page = await readPage({ limit: pageSize, offset });
    items.push(...page);
    if (page.length < pageSize) return items;
  }
}
