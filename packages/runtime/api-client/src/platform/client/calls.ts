// SPDX-License-Identifier: Apache-2.0
// Made from packages/runtime/api-client/src/platform/document.json. Change the document, then run "pnpm --filter @ever-pinler/runtime-api-generator generate".
import { operation } from '../../operation.ts';
import type { operations } from './schema.ts';

/** Adds an account of a plugin beside the first one. */
export const addPluginAccount = /* @__PURE__ */ operation<operations['addPluginAccount']>('POST', '/v1/platform/plugins/{id}/accounts');

/** Lists the modules of this installation, with what the workspace switched. */
export const listModules = /* @__PURE__ */ operation<operations['listModules']>('GET', '/v1/platform/modules');

/** Lists the plugins of this installation, with what the workspace set. */
export const listPlugins = /* @__PURE__ */ operation<operations['listPlugins']>('GET', '/v1/platform/plugins');

/** Removes the account of the workspace. */
export const removePluginAccount = /* @__PURE__ */ operation<operations['removePluginAccount']>('DELETE', '/v1/platform/plugins/{id}/account');

/** Removes an account beside the first one. */
export const removePluginMoreAccount = /* @__PURE__ */ operation<operations['removePluginMoreAccount']>('DELETE', '/v1/platform/plugins/{id}/accounts/{accountId}');

/** Saves fields of the account a plugin works with. */
export const savePluginAccount = /* @__PURE__ */ operation<operations['savePluginAccount']>('PATCH', '/v1/platform/plugins/{id}/account');

/** Saves the label and fields of an account beside the first one. */
export const savePluginMoreAccount = /* @__PURE__ */ operation<operations['savePluginMoreAccount']>('PATCH', '/v1/platform/plugins/{id}/accounts/{accountId}');

/** Replaces the settings of a plugin. */
export const savePluginSettings = /* @__PURE__ */ operation<operations['savePluginSettings']>('PUT', '/v1/platform/plugins/{id}/settings');

/** Switches a module on or off for the workspace. */
export const switchModule = /* @__PURE__ */ operation<operations['switchModule']>('PATCH', '/v1/platform/modules/{id}');

/** Switches a plugin on or off for the workspace. */
export const switchPlugin = /* @__PURE__ */ operation<operations['switchPlugin']>('PATCH', '/v1/platform/plugins/{id}');
