// SPDX-License-Identifier: Apache-2.0
// The public badge of a project: an image for a README that says on how many sites the product is listed, linked to
// the page that proves each listing. Turned on, replaced and turned off here.
import { ForEditors } from '@ever-pinler/contract-feature/view';
import { CopyField, ErrorMessage } from '@ever-pinler/kit-ui';
import { disableListingBadge, enableListingBadge, getListingBadge, type ListingBadge } from '@ever-pinler/runtime-api-client/api';
import { mutation, query, useCache } from '@ever-pinler/runtime-data';
import { Show } from 'solid-js';
import { listingBadgeCode, listingBadgeImagePath } from './labels.ts';
import { keyOf } from './parts.tsx';
import styles from './submissions.module.css';
import { text } from './texts/texts.ts';

export function ListingBadgePanel(props: { project: string }) {
  const cache = useCache();
  const key = () => keyOf(props.project, 'badge');
  const badge = query(() => ({
    key: key(),
    read: (signal) => getListingBadge({ path: { id: props.project }, signal }),
  }));
  const keep = (current: ListingBadge) => cache.write(key(), current);
  const turnOn = mutation({ run: () => enableListingBadge({ path: { id: props.project } }), onDone: keep });
  const turnOff = mutation({ run: () => disableListingBadge({ path: { id: props.project } }), onDone: keep });
  const busy = () => turnOn.working() || turnOff.working();
  const badgeId = () => badge.data()?.badgeId ?? null;
  return (
    <div class={`${styles.draft} ${styles.share}`}>
      <p class="muted">{text('badgeNote')}</p>
      <ErrorMessage error={badge.error() ?? turnOn.error() ?? turnOff.error()} />
      <Show when={badge.loading()}>
        <p role="status">{text('checkingBadge')}</p>
      </Show>
      <Show when={badgeId()} keyed>
        {(id) => <BadgeCode badgeId={id} />}
      </Show>
      <Show when={badge.data()}>
        <ForEditors first={!badgeId()} missing={text('badgeOff')}>
          <div class={`actions ${styles.actions}`}>
            <Show
              when={badgeId()}
              fallback={
                <button type="button" class="primary" disabled={busy()} onClick={() => turnOn.start()}>
                  {text('turnOnBadge')}
                </button>
              }
            >
              <button type="button" disabled={busy()} onClick={() => turnOn.start()}>
                {text('replaceBadge')}
              </button>
              <button type="button" disabled={busy()} onClick={() => turnOff.start()}>
                {text('turnOffBadge')}
              </button>
            </Show>
          </div>
        </ForEditors>
      </Show>
    </div>
  );
}

function BadgeCode(props: { badgeId: string }) {
  const code = () => listingBadgeCode(window.location.origin, props.badgeId);
  return (
    <>
      <a class={styles.badge} href={`/listed/${props.badgeId}`} target="_blank" rel="noreferrer">
        <img src={listingBadgeImagePath(props.badgeId)} height="20" alt={text('openListings')} />
      </a>
      <CopyField class={styles.record} label={text('markdown')} copyLabel={text('copyMarkdown')} value={code().markdown} />
      <CopyField class={styles.record} label={text('html')} copyLabel={text('copyHtml')} value={code().html} />
      <p class="muted">{text('badgeKept')}</p>
    </>
  );
}
