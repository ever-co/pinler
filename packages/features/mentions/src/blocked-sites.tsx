// SPDX-License-Identifier: Apache-2.0
// The sites a project never approaches. A blocked site covers its subdomains.
import { ErrorMessage } from '@ever-pinler/kit-ui';
import { blockDomains, unblockDomains } from '@ever-pinler/runtime-api-client/api';
import { mutation, useCache } from '@ever-pinler/runtime-data';
import { createSignal, For, Show } from 'solid-js';
import { keys } from './keys.ts';
import { linesOf } from './lines.ts';
import styles from './mentions.module.css';
import { ListField, Notice } from './parts.tsx';
import { text } from './texts/texts.ts';

function BlockedList(props: { sites: readonly string[]; working: boolean; onUnblock: (site: string) => void }) {
  return (
    <Show when={props.sites.length > 0} fallback={<p class="muted">{text('noneBlocked')}</p>}>
      <ul class={styles.boxed}>
        <For each={props.sites}>
          {(site) => (
            <li>
              <span>{site}</span>
              <button
                type="button"
                class="text-button"
                disabled={props.working}
                aria-label={text('unblockSite', { site })}
                onClick={() => props.onUnblock(site)}
              >
                {text('unblock')}
              </button>
            </li>
          )}
        </For>
      </ul>
    </Show>
  );
}

export function BlockedSites(props: { project: string; sites: readonly string[] }) {
  const cache = useCache();
  const [typed, setTyped] = createSignal('');
  const sites = () => linesOf(typed());
  function changed() {
    void cache.invalidate(keys.targeting(props.project));
    void cache.invalidate(keys.pitches(props.project));
    return cache.invalidate(keys.prospects(props.project));
  }
  const block = mutation({
    run: (domains: string[]) => blockDomains({ path: { id: props.project }, body: { domains } }),
    onDone: () => {
      setTyped('');
      return changed();
    },
  });
  const unblock = mutation({
    run: (site: string) => unblockDomains({ path: { id: props.project }, body: { domains: [site] } }),
    onDone: changed,
  });
  const skipped = () => block.answer()?.skipped ?? 0;
  function submit(event: SubmitEvent) {
    event.preventDefault();
    if (sites().length > 0) block.start(sites());
  }
  return (
    <form class={`${styles.form} ${styles.blocked}`} onSubmit={submit}>
      <h3>{text('blockedTitle')}</h3>
      <BlockedList sites={props.sites} working={unblock.working()} onUnblock={(site) => unblock.start(site)} />
      <ListField label={text('neverApproach')} rows={3} value={typed()} placeholder={text('neverApproachExample')} onValue={setTyped} />
      <p class={styles.help}>{text('blockNote')}</p>
      <Notice words={skipped() > 0 ? text('blockedSkipped', { count: skipped() }) : undefined} />
      <ErrorMessage error={block.error() ?? unblock.error()} />
      <div class={styles.actions}>
        <button type="submit" class="quiet" disabled={block.working() || sites().length === 0}>
          {block.working() ? text('blocking') : text('block')}
        </button>
      </div>
    </form>
  );
}
