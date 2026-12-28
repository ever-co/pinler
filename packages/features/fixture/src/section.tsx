// SPDX-License-Identifier: Apache-2.0
import type { SectionProps } from '@ever-pinler/contract-feature';
import { Slot } from '@ever-pinler/contract-feature/view';
import { useLocation } from '@solidjs/router';
import { Show } from 'solid-js';
import { ProviderSections } from './providers.tsx';

/** A section that tells what it was given. The field shows whether it was built anew. */
export default function Section(props: SectionProps) {
  const location = useLocation();
  const isHome = () => !/\/projects\/[^/]+\/(?!overview|si)/.test(location.pathname);
  return (
    <>
      <section class="panel" aria-label="Section">
        <h2>{props.project.name}</h2>
        <p data-testid="address">{location.pathname}</p>
        <p data-testid="base">{props.base}</p>
      </section>
      <Show when={isHome()}>
        <Slot name="overviewCards" given={{ project: props.project, base: props.base, days: 30 }} />
      </Show>
      <ProviderSections />
    </>
  );
}
