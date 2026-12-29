import { readdirSync, readFileSync } from 'node:fs';
import { isAbsolute, join } from 'node:path';
import { createHash } from 'node:crypto';
import { zstdDecompressSync } from 'node:zlib';
import { playbookSchema, type Playbook } from './schema.js';

const shipped = new URL('../../../catalog/', import.meta.url);

function jsonFiles(folder: string): string[] {
  return readdirSync(folder, { withFileTypes: true }).flatMap(entry => {
    const path = join(folder, entry.name);
    if (entry.isDirectory()) return jsonFiles(path);
    if (entry.name.endsWith('.json')) return [path];
    return [];
  });
}

function parse(path: string, value: unknown): Playbook {
  const result = playbookSchema.safeParse(value);
  if (result.success) return result.data;
  const detail = result.error.issues.map(issue => issue.path.join('.') + ' ' + issue.message).join('; ');
  throw new Error('Invalid destination playbook ' + path + ': ' + detail);
}

// Preserve the original ordering for recommendations. The Rust client also supports
// destinations whose delivery methods the TypeScript client cannot handle.
function bundledPlaybooks(): Playbook[] {
  const packed = readFileSync(new URL('pinler-catalog.json.zst', shipped));
  const lock = JSON.parse(readFileSync(new URL('lock.json', shipped), 'utf8'));
  if (lock.format !== 1 || lock.bytes !== packed.length || createHash('sha256').update(packed).digest('hex') !== lock.sha256) {
    throw new Error('The Pinler catalog differs from its lock. Run node scripts/catalog-update.mjs --check.');
  }
  const bundle = JSON.parse(zstdDecompressSync(packed, { maxOutputLength: 64 * 1024 * 1024 }).toString('utf8'));
  if (bundle.format !== lock.format || !Array.isArray(bundle.destinations) || bundle.destinations.length !== lock.counts.destinations) {
    throw new Error('Invalid Pinler destination catalog.');
  }
  const entries = new Map<string, Record<string, unknown>>();
  for (const entry of bundle.destinations) {
    if (typeof entry?.id !== 'string' || entries.has(entry.id)) throw new Error('Invalid or duplicate catalog destination ID.');
    entries.set(entry.id, entry);
  }
  const order: { id: string; path: string }[] = JSON.parse(readFileSync(new URL('legacy-destinations.json', shipped), 'utf8'));
  if (!Array.isArray(order) || order.length === 0) throw new Error('Missing Pinler destination selection.');
  return order.map(({ id, path }) => {
    const playbook = entries.get(id);
    if (!playbook) throw new Error('Missing catalog destination: ' + id);
    // Newer catalog metadata for manual forms is not used by this client.
    // Keep strict validation of operator files and all fields that affect automation.
    if (playbook.method === 'web-form' && playbook.automation === 'prepared') {
      const { signIn, plans, backlink, ...supported } = playbook;
      return parse(path, supported);
    }
    return parse(path, playbook);
  });
}

// Operator files extend the shipped catalog. A destination ID can only be defined once.
export function loadDestinations(extra = process.env.PINLER_DESTINATION_FILES, folder?: string): Playbook[] {
  const operatorFiles = extra?.split(',').map(file => file.trim()).filter(Boolean) ?? [];
  if (operatorFiles.some(file => !isAbsolute(file))) throw new Error('Destination files require absolute paths.');
  const fromFile = (file: string) => parse(file, JSON.parse(readFileSync(file, 'utf8')));
  const playbooks = folder === undefined ? bundledPlaybooks() : jsonFiles(folder).sort().map(fromFile);
  playbooks.push(...operatorFiles.map(fromFile));
  const ids = new Set<string>();
  for (const playbook of playbooks) {
    if (ids.has(playbook.id)) throw new Error('Duplicate destination ID: ' + playbook.id);
    ids.add(playbook.id);
  }
  for (const playbook of playbooks) {
    const missing = playbook.requires.find(requirement => !ids.has(requirement.destination));
    if (missing) throw new Error('Destination ' + playbook.id + ' requires an unknown destination: ' + missing.destination);
  }
  return playbooks;
}

export function isStale(playbook: Playbook, now = new Date()) {
  if (!playbook.verifiedAt) return true;
  const age = now.getTime() - Date.parse(playbook.verifiedAt + 'T00:00:00Z');
  return age > playbook.staleAfterDays * 86_400_000;
}

// A stale or unverified playbook is still useful, but only as a prepared entry for the person to check.
export function effectiveAutomation(playbook: Playbook, now = new Date()) {
  if (playbook.automation === 'automatic' && isStale(playbook, now)) return 'prepared' as const;
  return playbook.automation;
}
