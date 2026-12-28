import { createRequire } from 'node:module';
import type { AccountContext, WriterPlugin, WriterRequest } from '@ever-pinler/plugin-sdk';
import { claudeWriter } from './anthropic-writer.js';

const writers = new Map<string, WriterPlugin>();

export function registerWriter(plugin: WriterPlugin): void {
  const compatible = plugin?.version === 1
    && /^[a-z][a-z0-9-]{1,63}$/.test(plugin.id)
    && typeof plugin.name === 'string'
    && Array.isArray(plugin.credentialFields)
    && typeof plugin.configured === 'function'
    && typeof plugin.complete === 'function';
  if (!compatible) throw new Error('Incompatible writing model manifest.');
  if (writers.has(plugin.id)) throw new Error('Duplicate writing model: ' + plugin.id);
  writers.set(plugin.id, plugin);
}

registerWriter(claudeWriter);
// Operator-installed modules run with the API process permissions. Tenant inputs never select module paths.
const require = createRequire(import.meta.url);
for (const path of (process.env.PINLER_WRITER_MODULES || '').split(',').map(entry => entry.trim()).filter(Boolean)) {
  const loaded = require(path);
  registerWriter(loaded.default ?? loaded);
}

export function hasWriter(id: string) {
  return writers.has(id);
}

export function describeWriter(id: string, context: AccountContext = {}) {
  const writer = writers.get(id);
  if (!writer) throw new Error('Unknown writing model.');
  return { id: writer.id, name: writer.name, configured: writer.configured(context), credentialFields: writer.credentialFields };
}

export function listWriters(context: AccountContext = {}) {
  return [...writers.keys()].map(id => describeWriter(id, context));
}

export async function runWriter(id: string, request: WriterRequest, context: AccountContext) {
  const writer = writers.get(id);
  if (!writer) throw new Error('Unknown writing model.');
  if (!writer.configured(context)) throw new Error('Connect this writing model with an API key first.');
  return writer.complete(request, context);
}
