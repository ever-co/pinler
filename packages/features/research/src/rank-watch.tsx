// SPDX-License-Identifier: Apache-2.0
import { sharedKeys } from '@ever-pinler/contract-feature';
import { ErrorMessage, Field, Link, NativeSelect } from '@ever-pinler/kit-ui';
import { prepareKeywordRankWatch, type RankWatchDraft, saveKeywordRankWatch } from '@ever-pinler/runtime-api-client/api';
import { mutation, query, useCache } from '@ever-pinler/runtime-data';
import { useNavigate } from '@solidjs/router';
import { createSignal, Show } from 'solid-js';
import { watchId } from './keys.ts';
import styles from './research.module.css';
import { text } from './texts/texts.ts';

/** Where a keyword was found: the run it belongs to and its place in it. */
export interface KeywordSource {
  project: string;
  base: string;
  run: string;
}

function DraftForm(props: { draft: RankWatchDraft; working: boolean; onChange: () => void; onSave: (asked: { providerId: string; device?: string }) => void }) {
  const [provider, setProvider] = createSignal('');
  const [device, setDevice] = createSignal('');
  const selected = () => props.draft.providers.find(({ id }) => id === provider());
  const devices = () => selected()?.devices ?? [];
  const isReady = () => selected() !== undefined && (devices().length === 0 || device() !== '');
  const pickProvider = (id: string) => {
    setProvider(id);
    setDevice('');
    props.onChange();
  };
  return (
    <form
      class={styles.inlineForm}
      onSubmit={(event) => {
        event.preventDefault();
        if (isReady() && !props.working) props.onSave({ providerId: provider(), ...(device() ? { device: device() } : {}) });
      }}
    >
      <Field label={text('rankProvider')}>
        {(control) => (
          <NativeSelect
            id={control.id}
            required
            value={provider()}
            disabled={props.working}
            choices={[{ value: '', label: text('selectProvider') }, ...props.draft.providers.map(({ id, name }) => ({ value: id, label: name }))]}
            onPick={pickProvider}
          />
        )}
      </Field>
      <Show when={devices().length > 0}>
        <Field label={text('rankDevice')}>
          {(control) => (
            <NativeSelect
              id={control.id}
              required
              value={device()}
              disabled={props.working}
              choices={[{ value: '', label: text('selectDevice') }, ...devices().map((name) => ({ value: name, label: name }))]}
              onPick={setDevice}
            />
          )}
        </Field>
      </Show>
      <button type="submit" disabled={props.working || !isReady()}>
        {props.working ? text('saving') : text('saveRankWatch')}
      </button>
    </form>
  );
}

/** Follows where a found keyword ranks: a supplier that covers its place, a device, and the check waits on the watchlist. */
export function RankWatch(props: { source: KeywordSource; number: number }) {
  const cache = useCache();
  const navigate = useNavigate();
  const path = () => ({ id: props.source.project, runId: props.source.run, index: props.number - 1 });
  const draft = query(() => ({
    key: ['research', 'rank-watch', props.source.project, props.source.run, props.number],
    read: (signal) => prepareKeywordRankWatch({ path: path(), signal }),
  }));
  const save = mutation({
    run: (asked: { providerId: string; device?: string }) => saveKeywordRankWatch({ path: path(), body: asked }),
    onDone: async (item) => {
      await cache.invalidate([sharedKeys.watchlist, props.source.project]);
      navigate(`${props.source.base}/watchlist#${watchId(item.id)}`);
    },
    // A refusal can mean that the providers changed meanwhile.
    onFailed: () => draft.readAgain(),
  });
  const placeOf = ({ market, language, locationCode }: RankWatchDraft) =>
    [market, language, ...(locationCode === null ? [] : [text('rankLocation', { code: locationCode })])].join(' · ');
  return (
    <div class={styles.rank}>
      <ErrorMessage error={draft.error()} />
      <Show when={draft.loading()}>
        <p role="status">{text('checkingRank')}</p>
      </Show>
      <Show when={draft.data()}>
        {(found) => (
          <section aria-label={text('rankWatchFor', { keyword: found().keyword })}>
            <p>
              <strong>{text('rankWatch')}</strong> · {placeOf(found())}
            </p>
            <Show
              when={found().providers.length > 0}
              fallback={
                <p>
                  {text('noRankProvider')}{' '}
                  <Link class="text-link" href={`${props.source.base}/providers`}>
                    {text('manageProviders')}
                  </Link>
                </p>
              }
            >
              <DraftForm draft={found()} working={save.working()} onChange={() => save.reset()} onSave={(asked) => save.start(asked)} />
              <p>{text('rankHint')}</p>
              <ErrorMessage error={save.error()} />
            </Show>
          </section>
        )}
      </Show>
    </div>
  );
}
