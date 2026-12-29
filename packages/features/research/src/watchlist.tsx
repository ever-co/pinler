// SPDX-License-Identifier: Apache-2.0
import { type SectionProps, sharedKeys } from '@ever-pinler/contract-feature';
import { ForEditors } from '@ever-pinler/contract-feature/view';
import { Empty, ErrorMessage, Field, Link, LoadingRows, NativeSelect, useFragmentTarget } from '@ever-pinler/kit-ui';
import { readAll } from '@ever-pinler/runtime-api-client';
import { listProviders, listWatch, scheduleWatch, type WatchItem } from '@ever-pinler/runtime-api-client/api';
import { mutation, query, useCache } from '@ever-pinler/runtime-data';
import { useNavigate } from '@solidjs/router';
import { createSignal, For, Show } from 'solid-js';
import { Ask, AskButtons, type AskProps, AskToRun, priceOf } from './ask.tsx';
import { findingId } from './findings.ts';
import { keepFocus } from './focus.ts';
import { chosenHour, HourFields } from './hour.tsx';
import { intervalChoices, usualInterval } from './intervals.ts';
import { watchId } from './keys.ts';
import { subjectOf } from './labels.ts';
import { operationName } from './names.ts';
import { ResearchPacks } from './packs.tsx';
import { PriceNote } from './price.tsx';
import { requestKeys } from './request-keys.ts';
import styles from './research.module.css';
import { text } from './texts/texts.ts';

const isText = (value: unknown): value is string => typeof value === 'string' && value !== '';

/** Where a keyword was found: its market, language, place and device, as they were recorded with it. */
function placeOf(item: WatchItem, project: SectionProps['project']): string {
  const { country, locationCode, device } = item.input;
  const parts = [isText(country) ? country : project.market, project.language];
  if (typeof locationCode === 'number') parts.push(text('locationCode', { code: locationCode }));
  if (isText(device)) parts.push(device);
  return parts.join(' · ');
}

function AskToRepeat(props: AskProps & { base: string }) {
  const cache = useCache();
  const navigate = useNavigate();
  const price = priceOf(props);
  const [interval, setInterval] = createSignal(usualInterval);
  const hour = chosenHour(interval);
  const keys = requestKeys();
  const schedule = mutation({
    run: () => {
      const body = { intervalMinutes: Number(interval()), ...hour.asked() };
      return scheduleWatch({ path: { id: props.project, itemId: props.item.id }, body, requestKey: keys.of(body) });
    },
    onDone: async () => {
      await cache.invalidate([sharedKeys.schedules, props.project]);
      navigate(`${props.base}/schedules`);
    },
  });
  return (
    <Ask label={text('costOfRepeating', { name: props.item.name })} onAgree={() => schedule.start()}>
      <div class={styles.when}>
        <Field label={text('every')}>
          {(control) => <NativeSelect id={control.id} value={interval()} choices={intervalChoices()} onPick={setInterval} />}
        </Field>
        <HourFields hour={hour} project={props.project} />
      </div>
      <div class={styles.figures}>
        <p>{text('price')}</p>
        <div role="status" class={styles.figures}>
          <PriceNote price={price.found()} isRead={price.isRead()} />
        </div>
      </div>
      <AskButtons label={text('schedule')} working={schedule.working()} ready={price.isRead()} onCancel={props.onCancel} />
      <ErrorMessage error={schedule.error() ?? price.error()} />
    </Ask>
  );
}

function WatchEntry(props: { item: WatchItem; supplier: string; project: SectionProps['project']; base: string }) {
  const [asked, setAsked] = createSignal<'run' | 'repeat'>();
  const buttonId = (which: string) => `${watchId(props.item.id)}-${which}`;
  function cancel() {
    const opener = buttonId(asked() ?? '');
    setAsked(undefined);
    keepFocus(opener);
  }
  const navigate = useNavigate();
  const question = () => ({ item: props.item, project: props.project.id, onCancel: cancel });
  const facts = () => {
    const subject = subjectOf(props.item.input);
    const line = [text(`kind.${props.item.kind}`), operationName(props.item.capability), props.supplier];
    return subject && subject !== props.item.name ? [subject, ...line] : line;
  };
  const source = () => {
    const { sourceRunId, sourceObservation } = props.item;
    if (!sourceRunId || typeof sourceObservation !== 'number') return undefined;
    return `${props.base}/runs/${sourceRunId}#${findingId(sourceObservation + 1)}`;
  };
  return (
    <li class={styles.watch} id={watchId(props.item.id)} tabindex="-1">
      <div class={styles.label}>
        <h3>{props.item.name}</h3>
        <p class={styles.kind}>{facts().join(' · ')}</p>
        <Show when={source()}>
          {(href) => (
            <p class={styles.kind}>
              {placeOf(props.item, props.project)} ·{' '}
              <Link class="text-link" href={href()}>
                {text('sourceKeyword')}
              </Link>
            </p>
          )}
        </Show>
      </div>
      <Show when={!asked()}>
        <ForEditors>
          <div class={styles.buttons}>
            <button type="button" id={buttonId('repeat')} class="text-button" onClick={() => setAsked('repeat')}>
              {text('setSchedule')}
            </button>
            <button type="button" id={buttonId('run')} onClick={() => setAsked('run')}>
              {text('runNow')}
            </button>
          </div>
        </ForEditors>
      </Show>
      <Show when={asked() === 'run'}>
        <AskToRun {...question()} label={text('startNow')} onStarted={(run) => navigate(`${props.base}/runs/${run.id}`)} />
      </Show>
      <Show when={asked() === 'repeat'}>
        <AskToRepeat {...question()} base={props.base} />
      </Show>
    </li>
  );
}

/** The checks a project keeps, each to run now or to repeat, with the keyword a rank check came from. */
export default function Watchlist(props: SectionProps) {
  const project = () => props.project.id;
  const providers = query(() => ({ key: [sharedKeys.providers], read: (signal) => listProviders({ signal }) }));
  const items = query(() => ({
    key: [sharedKeys.watchlist, project()],
    read: (signal) => readAll((page) => listWatch({ path: { id: project() }, query: page, signal })),
  }));
  useFragmentTarget('watch-', () => items.data());
  const supplierName = (id: string) => providers.data()?.find((found) => found.id === id)?.name ?? id;
  return (
    <>
      <section class={`panel ${styles.plans}`} aria-labelledby="watchlist-title">
        <div class={styles.top}>
          <h2 id="watchlist-title" class={styles.panelHeading}>
            {text('savedResearch')}
          </h2>
          <Show when={(items.data()?.length ?? 0) > 0}>
            <ForEditors>
              <Link class="button-link" href={`${props.base}/research`}>
                {text('addItem')}
              </Link>
            </ForEditors>
          </Show>
        </div>
        <ErrorMessage error={items.error()} />
        <Show when={items.loading()}>
          <LoadingRows label={text('loadingWatchlist')} rows={4} />
        </Show>
        <Show when={items.succeeded() && items.data()?.length === 0}>
          <Empty title={text('noWatches')} icon="bookmark">
            <ForEditors first>
              <p>{text('noWatchesHint')}</p>
              <Link class="button-link" href={`${props.base}/research`}>
                {text('addItem')}
              </Link>
            </ForEditors>
          </Empty>
        </Show>
        <Show when={(items.data()?.length ?? 0) > 0}>
          <ul class={styles.list}>
            <For each={items.data() ?? []}>
              {(item) => (
                <WatchEntry item={item} supplier={supplierName(item.providerId)} project={props.project} base={props.base} />
              )}
            </For>
          </ul>
        </Show>
      </section>
      <ResearchPacks project={props.project} />
    </>
  );
}
