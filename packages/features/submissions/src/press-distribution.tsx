// SPDX-License-Identifier: Apache-2.0
// Where an approved press release goes and where it went live: the news services of the catalog with their rules and
// prices, for the person to send the text on, and the pages the person found it on, read for the release and its link.
import { ForEditors } from '@ever-pinler/contract-feature/view';
import { ErrorMessage } from '@ever-pinler/kit-ui';
import {
  addPressPickup,
  checkPressPickups,
  getPressDistribution,
  type PressDistribution,
  type PressOutlet,
  type PressPickup,
  removePressPickup,
} from '@ever-pinler/runtime-api-client/api';
import { mutation, query, useCache } from '@ever-pinler/runtime-data';
import { For, Show } from 'solid-js';
import { displayDate, monogramOf } from './labels.ts';
import { keyOf, OutLink } from './parts.tsx';
import { citedPages, outletPrice, outletRule, pickupCited, pickupDomains, pickupLink, pickupQuestions, pickupState } from './press-labels.ts';
import styles from './press.module.css';
import submissions from './submissions.module.css';
import { text } from './texts/texts.ts';

function Outlet(props: { outlet: PressOutlet }) {
  return (
    <li class={submissions.item}>
      <span class={submissions.mark} aria-hidden="true">
        {monogramOf(props.outlet.name)}
      </span>
      <div class={submissions.itemBody}>
        <h5>{props.outlet.name}</h5>
        <p class={submissions.muted}>{[outletPrice(props.outlet), outletRule(props.outlet)].join(' · ')}</p>
        <Show when={props.outlet.checklist.length > 0}>
          <p class={submissions.muted}>{props.outlet.checklist.join(' ')}</p>
        </Show>
      </div>
      <div class={submissions.itemControls}>
        <Show when={props.outlet.rulesUrl}>{(rules) => <OutLink href={rules()}>{text('outletRules')}</OutLink>}</Show>
        <OutLink href={props.outlet.url}>{text('sendOn', { name: props.outlet.name })}</OutLink>
      </div>
    </li>
  );
}

function Pickup(props: { pickup: PressPickup; busy: boolean; onRemove: () => void }) {
  return (
    <li class={submissions.item}>
      <span class={submissions.mark} aria-hidden="true">
        {monogramOf(props.pickup.site)}
      </span>
      <div class={submissions.itemBody}>
        <h5>
          <OutLink href={props.pickup.url}>{props.pickup.site}</OutLink>
        </h5>
        <p class={submissions.muted}>{[pickupState(props.pickup), pickupLink(props.pickup), pickupDomains(props.pickup)].join(' · ')}</p>
        <Show when={pickupCited(props.pickup)}>
          {(cited) => <p class={`${submissions.muted} ${styles.cited}`}>{[cited(), pickupQuestions(props.pickup)].filter(Boolean).join('. ')}</p>}
        </Show>
        <p class={submissions.muted}>{text('pickupReadOn', { day: displayDate(props.pickup.checkedAt) })}</p>
      </div>
      <ForEditors>
        <div class={submissions.itemControls}>
          <button type="button" class="text-button" disabled={props.busy} onClick={() => props.onRemove()}>
            {text('stopFollowing')}
          </button>
        </div>
      </ForEditors>
    </li>
  );
}

/** Shown under an approved release: Pinler hands the text over and reads the pages, it never sends a release. */
export function ReleaseDistribution(props: { project: string; releaseId: string }) {
  const cache = useCache();
  const key = () => [...keyOf(props.project, 'press'), 'distribution', props.releaseId];
  const path = () => ({ id: props.project, releaseId: props.releaseId });
  const view = query(() => ({ key: key(), read: (signal) => getPressDistribution({ path: path(), signal }) }));
  const show = (found: PressDistribution) => cache.write(key(), found);
  const add = mutation({ run: (url: string) => addPressPickup({ path: path(), body: { url } }), onDone: show });
  const check = mutation({ run: () => checkPressPickups({ path: path() }), onDone: show });
  const remove = mutation({ run: (pickupId: string) => removePressPickup({ path: { ...path(), pickupId } }), onDone: show });
  const busy = () => add.working() || check.working() || remove.working();
  return (
    <>
      <div class={styles.section}>
        <h4>{text('whereToSend')}</h4>
        <p class="muted">{text('whereToSendNote')}</p>
        <ErrorMessage error={view.error()} />
        <Show when={view.data()}>
          {(found) => (
            <Show when={found().outlets.length > 0} fallback={<p class="muted">{text('noOutlets')}</p>}>
              <ul class={submissions.items} aria-label={text('newsServices')}>
                <For each={found().outlets}>{(outlet) => <Outlet outlet={outlet} />}</For>
              </ul>
            </Show>
          )}
        </Show>
      </div>
      <div class={styles.section}>
        <div class={styles.sectionHead}>
          <h4>{text('whereItWentLive')}</h4>
          <Show when={view.data()?.pickups.length}>
            <ForEditors>
              <button type="button" disabled={busy()} onClick={() => check.start(undefined)}>
                {check.working() ? text('readingPages') : text('readPagesAgain')}
              </button>
            </ForEditors>
          </Show>
        </div>
        <p class="muted">{text('whereItWentLiveNote')}</p>
        <Show when={citedPages(view.data()?.pickups ?? [])}>{(said) => <p>{said()}</p>}</Show>
        <Show when={view.data()?.pickups}>
          {(pickups) => (
            <Show when={pickups().length > 0}>
              <ul class={submissions.items} aria-label={text('pickupsList')}>
                <For each={pickups()}>{(pickup) => <Pickup pickup={pickup} busy={busy()} onRemove={() => remove.start(pickup.id)} />}</For>
              </ul>
            </Show>
          )}
        </Show>
        <ForEditors>
          <form
            class={styles.inline}
            onSubmit={(event) => {
              event.preventDefault();
              const form = event.currentTarget;
              add.start(String(new FormData(form).get('url') ?? '').trim());
              form.reset();
            }}
          >
            <label>
              {text('pickupAddress')}
              <input name="url" type="url" required pattern="https://.*" placeholder={text('addressExample')} />
            </label>
            <button type="submit" disabled={busy()}>
              {add.working() ? text('readingPage') : text('followPage')}
            </button>
          </form>
        </ForEditors>
        <ErrorMessage error={add.error() ?? check.error() ?? remove.error()} />
      </div>
    </>
  );
}
