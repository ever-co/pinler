// SPDX-License-Identifier: Apache-2.0
// What the providers page shows of each provider, worked out from what the server answered.
import type {
  ConnectionsCredentialField,
  ConnectionsProvider,
  ConnectionsProviderKind,
  ConnectionsProviderSettings,
} from '@ever-pinler/runtime-api-client/api';

/** The order of the groups on the page. */
export const kinds: readonly ConnectionsProviderKind[] = ['research', 'answers', 'writing', 'site-data', 'code'];

export interface ProviderGroup {
  kind: ConnectionsProviderKind;
  providers: ConnectionsProvider[];
}

/** The providers by what they are for, without those whose row another feature draws. Empty groups are left out. */
export function groupsOf(providers: readonly ConnectionsProvider[], drawnElsewhere: ReadonlySet<string>): ProviderGroup[] {
  const shown = providers.filter(({ id }) => !drawnElsewhere.has(id));
  const groups = kinds.map((kind) => ({ kind, providers: shown.filter((provider) => provider.kind === kind) }));
  return groups.filter((group) => group.providers.length > 0);
}

export type ProviderStatus = 'disabled' | 'ready' | 'setupRequired';

/** The state beside the name of a provider, as the old page named it. */
export function statusOf(provider: Pick<ConnectionsProvider, 'enabled' | 'configured'>): ProviderStatus {
  if (!provider.enabled) return 'disabled';
  return provider.configured ? 'ready' : 'setupRequired';
}

/**
 * The fields a save sends: a secret whenever one is typed, any other value when it is typed and differs from the saved
 * one. A value of only spaces is no value; a secret is sent as typed, the others without the spaces around them.
 */
export function changedCredentials(
  fields: readonly ConnectionsCredentialField[],
  saved: Readonly<Record<string, string>>,
  typed: (name: string) => string,
): Record<string, string> {
  const changes: Record<string, string> = {};
  for (const field of fields) {
    const raw = typed(field.name);
    const value = field.secret ? raw : raw.trim();
    if (!value.trim()) continue;
    if (field.secret || value !== saved[field.name]) changes[field.name] = value;
  }
  return changes;
}

/** Whether the person can take the keys of this workspace away. */
export function canDisconnect(settings: ConnectionsProviderSettings): boolean {
  if (!settings.storageAvailable) return false;
  if (settings.storedKeys.length > 0) return true;
  return settings.credentialFields.length > 0 && settings.enabled && settings.configured;
}

export type FieldNote = 'secretSaved' | 'required' | 'optional';

/** The word beside the label of a field. */
export function noteOf(field: ConnectionsCredentialField, storedKeys: readonly string[]): FieldNote {
  if (field.secret && storedKeys.includes(field.name)) return 'secretSaved';
  return field.required ? 'required' : 'optional';
}
