// SPDX-License-Identifier: Apache-2.0
import { Slot } from '@ever-pinler/contract-feature/view';
import { useLocation } from '@solidjs/router';
import { Show } from 'solid-js';

/** The sections other features bring to the providers page, with and without a project. */
export function ProviderSections() {
  const location = useLocation();
  const isProviders = () => location.pathname.endsWith('/providers');
  return (
    <Show when={isProviders()}>
      <Slot name="providerSections" given={{}} />
    </Show>
  );
}
