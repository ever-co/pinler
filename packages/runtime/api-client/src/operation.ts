// SPDX-License-Identifier: Apache-2.0
import { type Call, call } from './call.ts';

/** What the API description says about one operation. */
export interface OperationShape {
  parameters: { path?: object; query?: object };
  requestBody?: unknown;
  responses: object;
}

/** How the server treats a repeated request of this operation. */
export type RequestKeyRule = 'none' | 'optional' | 'required';

type JsonOf<Content, Otherwise> = Content extends { content: { 'application/json': infer Json } } ? Json : Otherwise;
type SuccessStatus = 200 | 201 | 202 | 203 | 204;

/** What the server answers when it worked. An answer without a body is `null`. */
export type AnswerOf<Shape extends OperationShape> = {
  [Status in keyof Shape['responses'] & SuccessStatus]: JsonOf<Shape['responses'][Status], null>;
}[keyof Shape['responses'] & SuccessStatus];

type Given<Value> = Exclude<Value, undefined>;
/** One member of the input: not there, optional or wanted, as the description says. */
type Member<Name extends string, Value> = [Given<Value>] extends [never]
  ? { [Key in Name]?: never }
  : undefined extends Value
    ? { [Key in Name]?: Given<Value> }
    : { [Key in Name]: Value };
type KeyMember<Rule extends RequestKeyRule> = Rule extends 'none'
  ? { requestKey?: never }
  : Rule extends 'required'
    ? { requestKey: string }
    : { requestKey?: string };

export type InputOf<Shape extends OperationShape, Rule extends RequestKeyRule = 'none'> = Member<
  'path',
  Shape['parameters']['path']
> &
  Member<'query', Shape['parameters']['query']> &
  Member<'body', JsonOf<Shape['requestBody'], undefined>> &
  KeyMember<Rule> & { signal?: AbortSignal };

type Arguments<Input> = object extends Input ? [input?: Input] : [input: Input];

/** An operation of the API as a function. */
export type Operation<Shape extends OperationShape, Rule extends RequestKeyRule = 'none'> = (
  ...given: Arguments<InputOf<Shape, Rule>>
) => Promise<AnswerOf<Shape>>;

type Place<Shape extends OperationShape> = Member<'path', Shape['parameters']['path']> & Member<'query', Shape['parameters']['query']>;

interface AnyPlace {
  path?: object;
  query?: object;
}

interface AnyInput extends AnyPlace {
  body?: unknown;
  requestKey?: string;
  signal?: AbortSignal;
}

const serverPath = '/api';
// A browser takes `.` and `..` out of an address, encoded or not, and the call would reach another operation.
const unusable = new Set<unknown>([undefined, '', '.', '..']);

function fillPath(template: string, path: object = {}): string {
  const values = new Map<string, unknown>(Object.entries(path));
  return template.replace(/\{(\w+)\}/g, (_place, name: string) => {
    const value = values.get(name);
    if (unusable.has(value)) throw new Error(`The address ${template} needs a value for "${name}".`);
    return encodeURIComponent(String(value));
  });
}

/** A list becomes the same name several times, and a value that is not there is left out. */
function searchOf(query: object = {}): string {
  const search = new URLSearchParams();
  for (const [name, value] of Object.entries(query)) {
    for (const single of [value].flat()) {
      if (single !== undefined && single !== null) search.append(name, String(single));
    }
  }
  if (search.size === 0) return '';
  return `?${search}`;
}

function addressOf(template: string, { path, query }: AnyPlace): string {
  return serverPath + fillPath(template, path) + searchOf(query);
}

/** Makes the function for one operation. Only the generated client calls it. */
export function operation<Shape extends OperationShape, Rule extends RequestKeyRule = 'none'>(
  method: NonNullable<Call['method']>,
  template: string,
): Operation<Shape, Rule> {
  return (...[input]) => {
    const given: AnyInput = input ?? {};
    const { body, requestKey, signal } = given;
    return call<AnswerOf<Shape>>(addressOf(template, given), { method, body, requestKey, signal });
  };
}

/** Makes the function that gives the address of a page or a file, for a frame or a download. Only the generated client calls it. */
export function file<Shape extends OperationShape>(template: string): (...given: Arguments<Place<Shape>>) => string {
  return (...[place]) => addressOf(template, place ?? {});
}
