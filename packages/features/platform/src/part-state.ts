// SPDX-License-Identifier: Apache-2.0
import type { Plugin } from '@ever-pinler/runtime-api-client/platform';

export type PluginState = 'off' | 'checking' | 'check-failed' | 'needs-setup' | 'ready';

/** The one thing to know about a plugin. What a check found comes first, also while the plugin is off. */
export function stateOf({ on, configured, check }: Pick<Plugin, 'on' | 'configured' | 'check'>): PluginState {
  if (check?.state === 'waiting') return 'checking';
  if (check?.state === 'failed') return 'check-failed';
  if (!on) return 'off';
  if (!configured) return 'needs-setup';
  return 'ready';
}
