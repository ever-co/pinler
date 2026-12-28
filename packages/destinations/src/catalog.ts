import { readdirSync, readFileSync } from 'node:fs';
import { isAbsolute, join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { playbookSchema, type Playbook } from './schema.js';

const shipped = fileURLToPath(new URL('../catalog/', import.meta.url));

function jsonFiles(folder: string): string[] {
  return readdirSync(folder, { withFileTypes: true }).flatMap(entry => {
    const path = join(folder, entry.name);
    if (entry.isDirectory()) return jsonFiles(path);
    if (entry.name.endsWith('.json')) return [path];
    return [];
  });
}

function parse(path: string): Playbook {
  const result = playbookSchema.safeParse(JSON.parse(readFileSync(path, 'utf8')));
  if (result.success) return result.data;
  const detail = result.error.issues.map(issue => issue.path.join('.') + ' ' + issue.message).join('; ');
  throw new Error('Invalid destination playbook ' + path + ': ' + detail);
}

// Operator files extend the shipped catalog. A destination ID can only be defined once.
export function loadDestinations(extra = process.env.PINLER_DESTINATION_FILES, folder = shipped): Playbook[] {
  const operatorFiles = extra?.split(',').map(file => file.trim()).filter(Boolean) ?? [];
  if (operatorFiles.some(file => !isAbsolute(file))) throw new Error('Destination files require absolute paths.');
  const playbooks = [...jsonFiles(folder).sort(), ...operatorFiles].map(parse);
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
