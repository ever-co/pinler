// SPDX-License-Identifier: Apache-2.0
// Made from packages/runtime/api-client/src/example/document.json. Change the document, then run "pnpm --filter @ever-pinler/runtime-api-generator generate".
import { file, operation } from '../../operation.ts';
import type { operations } from './schema.ts';

/** Adds a word. */
export const addWord = /* @__PURE__ */ operation<operations['addWord'], 'optional'>('POST', '/v1/words');

/** Lists the words of the workspace. */
export const listWords = /* @__PURE__ */ operation<operations['listWords']>('GET', '/v1/words');

/** Orders a print of a word. */
export const orderPrint = /* @__PURE__ */ operation<operations['orderPrint'], 'required'>('POST', '/v1/words/{id}/orders');

/** A word as a picture. */
export const readPicture = /* @__PURE__ */ file<operations['readPicture']>('/v1/words/{id}/picture.svg');

/** Reads a word. */
export const readWord = /* @__PURE__ */ operation<operations['readWord']>('GET', '/v1/words/{id}');

/** Removes a word. */
export const removeWord = /* @__PURE__ */ operation<operations['removeWord']>('DELETE', '/v1/words/{id}');
