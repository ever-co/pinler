// SPDX-License-Identifier: Apache-2.0
// The providers page: the providers of the workspace by what they are for, then the rows other features bring.
import { sharedKeys } from '@ever-pinler/contract-feature';
import { createMayChange, Slot, useFrame } from '@ever-pinler/contract-feature/view';
import { Empty, ErrorMessage, useFragmentTarget } from '@ever-pinler/kit-ui';
import { listProviders } from '@ever-pinler/runtime-api-client/api';
import { query } from '@ever-pinler/runtime-data';
import { For, Show } from 'solid-js';
import { ProviderRow } from './provider-row.tsx';
import { groupsOf, type ProviderGroup } from './providers.ts';
import { text } from './texts/texts.ts';

const providersKey = [sharedKeys.providers] as const;
/** Where a page sends a person who has no writing model yet: the panel with all of them. */
const writingModels = 'writing-models';

function introOf(group: ProviderGroup) {
  if (group.kind === 'answers' || group.kind === 'writing' || group.kind === 'site-data') return text(`intro.${group.kind}`);
  return undefined;
}

function Group(props: { group: ProviderGroup }) {
  const headingId = () => `providers-${props.group.kind}`;
  return (
    <section
      id={props.group.kind === 'writing' ? writingModels : undefined}
      class="panel"
      aria-labelledby={headingId()}
      tabindex={props.group.kind === 'writing' ? '-1' : undefined}
    >
      <div class="panel-title">
        <h2 id={headingId()}>{text(`kind.${props.group.kind}`)}</h2>
      </div>
      <Show when={introOf(props.group)}>{(intro) => <p class="muted">{intro()}</p>}</Show>
      <div class="provider-list">
        <For each={props.group.providers} keyed={(provider) => provider.id}>
          {(provider) => <ProviderRow provider={provider()} />}
        </For>
      </div>
    </section>
  );
}

export default function ProvidersPage() {
  const frame = useFrame();
  const isOwner = createMayChange('owner');
  const providers = query(() => ({ key: providersKey, read: (signal) => listProviders({ signal }) }));
  // A feature that draws the row of a provider itself, as submissions does for the code host, takes its id.
  const drawnElsewhere = () => new Set(frame.features().providerSections.map(({ entry }) => entry.id));
  const groups = () => groupsOf(providers.data() ?? [], drawnElsewhere());
  const isEmpty = () => providers.data()?.length === 0 && drawnElsewhere().size === 0;
  useFragmentTarget('provider-', providers.data);
  useFragmentTarget(writingModels, providers.data);
  return (
    <div class="stack">
      <ErrorMessage error={providers.error()} />
      <Show when={!isOwner()}>
        <p class="muted">{text('ownersConnect')}</p>
      </Show>
      <Show when={providers.pending()}>
        <p role="status">{text('loadingProviders')}</p>
      </Show>
      <For each={groups()} keyed={(group) => group.kind}>
        {(group) => <Group group={group()} />}
      </For>
      <Slot name="providerSections" given={{}} />
      <Show when={isEmpty()}>
        <Empty title={text('noProviders')}>
          <p>{text('noProvidersHint')}</p>
        </Empty>
      </Show>
    </div>
  );
}
