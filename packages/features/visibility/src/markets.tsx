// SPDX-License-Identifier: Apache-2.0
import { ErrorMessage, Field, LoadingRows, NativeSelect } from '@ever-pinler/kit-ui';
import { listMarkets, type MarketView, saveMarkets } from '@ever-pinler/runtime-api-client/api';
import { mutation, query, useCache } from '@ever-pinler/runtime-data';
import { createSignal, For, Show } from 'solid-js';
import { countries, countryLabel, languageLabel, languages } from './market-names.ts';
import { text } from './texts/texts.ts';
import styles from './visibility.module.css';

const same = (one: MarketView, other: MarketView) => one.country === other.country && one.language === other.language;
const nameOf = (market: MarketView) => text('marketNamed', { country: countryLabel(market.country), language: languageLabel(market.language) });

function MarketList(props: { project: string; markets: readonly MarketView[] }) {
  const cache = useCache();
  const [country, setCountry] = createSignal('US');
  const [language, setLanguage] = createSignal('en');
  const save = mutation({
    run: (markets: MarketView[]) => saveMarkets({ path: { id: props.project }, body: { markets } }),
    onSettled: () => cache.invalidate(['visibility', 'markets', props.project]),
  });
  const added = (): MarketView => ({ country: country(), language: language(), isDefault: false });
  const isThere = () => props.markets.some((one) => same(one, added()));
  const without = (market: MarketView) => props.markets.filter((one) => !same(one, market)).map((one) => ({ ...one }));
  const withDefault = (market: MarketView) => props.markets.map((one) => ({ ...one, isDefault: same(one, market) }));
  return (
    <div class={styles.tracking}>
      <ul class={styles.markets}>
        <For each={props.markets}>
          {(market) => (
            <li>
              <span>{nameOf(market)}</span>
              <Show
                when={!market.isDefault}
                fallback={<span class={styles.muted}>{text('isDefaultMarket')}</span>}
              >
                <span class={styles.rowButtons}>
                  <button type="button" class="quiet" disabled={save.working()} aria-label={text('makeDefaultOf', { market: nameOf(market) })} onClick={() => save.start(withDefault(market))}>
                    {text('makeDefault')}
                  </button>
                  <button type="button" class="quiet" disabled={save.working()} aria-label={text('removeMarketOf', { market: nameOf(market) })} onClick={() => save.start(without(market))}>
                    {text('removeMarket')}
                  </button>
                </span>
              </Show>
            </li>
          )}
        </For>
      </ul>
      <form
        class={styles.importForm}
        onSubmit={(event) => {
          event.preventDefault();
          save.start([...props.markets.map((one) => ({ ...one })), added()]);
        }}
      >
        <Field label={text('country')}>{(control) => <NativeSelect id={control.id} value={country()} choices={countries()} onPick={setCountry} />}</Field>
        <Field label={text('language')}>{(control) => <NativeSelect id={control.id} value={language()} choices={languages()} onPick={setLanguage} />}</Field>
        <div class="actions">
          <button type="submit" class="quiet" disabled={save.working() || isThere()}>
            {text('addMarket')}
          </button>
        </div>
        <ErrorMessage error={save.error()} />
      </form>
    </div>
  );
}

/** Where the prompts are asked from, and in which language. */
export function Markets(props: { project: string }) {
  const list = query(() => ({ key: ['visibility', 'markets', props.project], read: (signal) => listMarkets({ path: { id: props.project }, signal }) }));
  return (
    <section class="panel" aria-labelledby="visibility-markets">
      <h2 id="visibility-markets" class={styles.heading}>{text('marketsTitle')}</h2>
      <p class={styles.hint}>{text('marketsNote')}</p>
      <ErrorMessage error={list.error()} />
      <Show when={list.data()} fallback={<Show when={!list.error()}><LoadingRows label={text('marketsLoading')} rows={2} /></Show>}>
        {(found) => <MarketList project={props.project} markets={found().markets} />}
      </Show>
    </section>
  );
}
