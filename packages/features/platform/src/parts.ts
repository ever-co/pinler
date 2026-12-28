// SPDX-License-Identifier: Apache-2.0
import { allows } from '@ever-pinler/contract-feature';
import { useFrame } from '@ever-pinler/contract-feature/view';
import { ApiError } from '@ever-pinler/runtime-api-client';
import { listModules, listPlugins, type Module, type Plugin } from '@ever-pinler/runtime-api-client/platform';
import { query, useCache } from '@ever-pinler/runtime-data';

const everything = ['platform'];
const modulesKey = ['platform', 'modules'];
const pluginsKey = ['platform', 'plugins'];
const whileChecking = 2_000;
const conflict = 409;

export const readModules = () => query(() => ({ key: modulesKey, read: (signal) => listModules({ signal }) }));

/** Reads again by itself as long as the server checks what was just saved. */
export const readPlugins = () =>
  query(() => ({
    key: pluginsKey,
    read: (signal) => listPlugins({ signal }),
    poll: (plugins: Plugin[] | undefined) => {
      const isChecking = plugins?.some(({ check }) => check?.state === 'waiting') ?? false;
      return isChecking && whileChecking;
    },
  }));

function exchange<Part extends { id: string }>(changed: Part) {
  return (parts: Part[] | undefined) => parts?.map((part) => (part.id === changed.id ? changed : part));
}

/** Whether the person may change something here, and what to do with the answers. */
export function useParts() {
  const cache = useCache();
  const frame = useFrame();
  const keepPlugin = (plugin: Plugin) => cache.write(pluginsKey, exchange(plugin));

  // What is switched decides what the app shows, and one module can hold another one on.
  function afterSwitch() {
    cache.invalidate(everything);
    void frame.refresh().catch(() => undefined);
  }
  // The server knows something this page does not, for example a change in another window.
  function readAfterConflict(error: unknown) {
    const isOutdated = error instanceof ApiError && error.status === conflict;
    if (isOutdated) cache.invalidate(everything);
  }
  return {
    readAfterConflict,
    mayChange: () => allows({ role: 'owner' }, frame.viewer()),
    keepPlugin,
    moduleSwitched(module: Module) {
      cache.write(modulesKey, exchange(module));
      afterSwitch();
    },
    pluginSwitched(plugin: Plugin) {
      keepPlugin(plugin);
      afterSwitch();
    },
  };
}
