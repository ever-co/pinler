import { registryDescriptionMaxLength } from './mcp-registry.js';
import { entryValues, render, type EntryProfile } from './render.js';
import type { Playbook } from './schema.js';

function listLine(playbook: Playbook) {
  if (playbook.target?.layout !== 'markdown-list') return undefined;
  return playbook.entry;
}

export function takesListLine(playbook: Playbook) {
  return Boolean(listLine(playbook));
}

export function takesRegistryDescription(playbook: Playbook) {
  return playbook.registry?.api === 'mcp-registry';
}

// The longest summary the destination shows. Null when the destination sets no limit of its own.
export function summaryMaxLength(playbook: Playbook) {
  const line = listLine(playbook);
  if (line) return line.summaryMaxLength;
  if (takesRegistryDescription(playbook)) return registryDescriptionMaxLength;
  return null;
}

// The draft's entry that carries a summary: the whole line for a Markdown list, the summary itself anywhere else.
export function entryWithSummary(playbook: Playbook, profile: EntryProfile, summary: string, section: string | null) {
  const line = listLine(playbook);
  if (!line) return summary;
  return render(line.template, entryValues({ ...profile, summary }, section ?? ''));
}
