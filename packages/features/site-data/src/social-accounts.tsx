// SPDX-License-Identifier: Apache-2.0
import { useFrame } from '@ever-pinler/contract-feature/view';
import { Dialog, ErrorMessage, Field, Link, NativeSelect } from '@ever-pinler/kit-ui';
import {
  addSocialAccount, discoverSocialAccounts, refreshDueSocialAccounts, refreshSocialAccount, removeSocialAccount, setSocialBudget,
  type SocialAccount, type SocialAccountInput, type SocialReport, updateSocialAccount,
} from '@ever-pinler/runtime-api-client/api';
import { mutation, useCache } from '@ever-pinler/runtime-data';
import { displayTime, safeUrl } from '@ever-pinler/runtime-strings';
import { createSignal, For, Show, untrack } from 'solid-js';
import styles from './site-data.module.css';
import { accountName, dollars, estimated, month } from './social-data.ts';
import { text } from './texts/texts.ts';

function handleHint(network: string) {
  const known = ['x', 'linkedin', 'facebook', 'youtube', 'tiktok', 'instagram'] as const;
  const id = known.find((item) => item === network);
  return id ? text(`socialHint.${id}`) : undefined;
}

interface AccountProps {
  project: string;
  report: SocialReport;
  canManage: boolean;
}

export function Setup(props: AccountProps) {
  const cache = useCache();
  const frame = useFrame();
  const budget = mutation({
    run: (dailyCents: number) => setSocialBudget({ path: { projectId: props.project }, body: { dailyCents } }),
    onDone: () => cache.invalidate(['site-data', 'social']),
  });
  const due = mutation({
    run: () => refreshDueSocialAccounts({ path: { projectId: props.project } }),
    onDone: () => cache.invalidate(['site-data', 'social', props.project]),
  });
  const monthly = () => dollars(estimated(props.report));
  const limited = () => props.report.dailyLimitMicros === 0;
  const spent = () => props.report.reservedMicros >= props.report.dailyLimitMicros;
  return (
    <details class={`panel ${styles.costs}`} open={!props.report.connected || spent() || props.report.halted || !props.report.accounts.length}>
      <summary>
        {text('socialCosts')}
        <Show when={props.report.accounts.length > 0}>
          <span class={styles.small}>{text('socialEstimate', { amount: monthly() })}</span>
        </Show>
      </summary>
      <div class={styles.setting}>
        <p class={styles.muted}>{text('socialEstimates')}</p>
        <dl class={styles.prices}>
          <For each={props.report.networks}>
            {(network) => <div><dt>{network.title}</dt><dd>{dollars(network.dailyMicros * 30)}</dd></div>}
          </For>
        </dl>
        <p class={styles.small}>{text('socialHistoryCost')}</p>
        <Show when={!props.report.connected}>
          <p class={styles.muted}>{text('socialConnectNote')}</p>
        </Show>
        <Show when={props.canManage} fallback={<p class={styles.muted}>{text('socialOwner')}</p>}>
          <div class={styles.buttons}>
            <Link class="text-link" href="/settings/modules#plugin-ever.social.treg">
              {text(props.report.connected ? 'socialConnected' : 'socialSetup')}
            </Link>
          </div>
          <p class={styles.muted}>
            {text('socialReserved', { amount: dollars(props.report.reservedMicros, 6), limit: dollars(props.report.dailyLimitMicros) })}
          </p>
          <Show when={props.report.halted}><p class="notice error">{text('socialHalted')}</p></Show>
          <form class={styles.limit} onSubmit={(event) => {
            event.preventDefault();
            budget.start(Math.round(Number(new FormData(event.currentTarget).get('limit')) * 100));
          }}>
            <Field label={text('socialLimit')} help={text('socialLimitHelp')}>
              {(field) => <input id={field.id} aria-describedby={field.describedBy} name="limit" type="number" step="0.01" min="0" max="100"
                required value={props.report.dailyLimitMicros / 1_000_000} onInput={() => budget.reset()} />}
            </Field>
            <button type="submit" disabled={budget.working()}>{text('socialLimitSave')}</button>
            <Show when={budget.succeeded()}><span role="status">{text('socialLimitSaved')}</span></Show>
          </form>
          <ErrorMessage error={budget.error()} />
          <Show when={props.report.connected && props.report.accounts.length > 0}>
            <div class={styles.buttons}>
              <button type="button" disabled={due.working() || budget.working() || spent() || props.report.halted} onClick={() => due.start()}>
                {text('socialReadDue')}
              </button>
              <span class={styles.small}>{text('socialReadDueNote')}</span>
            </div>
            <ErrorMessage error={due.error()} />
            <Show when={due.answer()}>{(answer) => <span role="status">{text('socialDueCount', { count: answer().queued })}</span>}</Show>
          </Show>
        </Show>
        <Show when={limited() || !props.canManage}>
          <p class={styles.small}>{limited() ? text('socialNoLimit') : text('socialLimitSet', { amount: dollars(props.report.dailyLimitMicros) })}</p>
        </Show>
        <Show when={frame.viewer().credential === 'account' && !frame.viewer().visitor && !frame.viewer().demoRole}>
          <p class={styles.small}>
            {text('socialMcpHelp')}{' '}
            <Link class="text-link" href="/account/integration-keys">{text('socialMcp')}</Link>
          </p>
        </Show>
      </div>
    </details>
  );
}

export interface EditProps extends AccountProps {
  initial?: SocialAccount;
  domain: string;
  onClose: () => void;
  onSelect: (id: string) => void;
}

/** Discovery is a preview. Only the profiles the owner selects enter the collection schedule. */
export function EditAccount(props: EditProps) {
  const cache = useCache();
  const original = untrack(() => props.initial);
  const [network, setNetwork] = createSignal(original?.network ?? untrack(() => props.report.networks[0]?.network) ?? '');
  const [handle, setHandle] = createSignal(original?.handle ?? '');
  const [competitor, setCompetitor] = createSignal(Boolean(original?.competitor));
  const [brand, setBrand] = createSignal(original?.competitor ?? '');
  const knownBrands = () => props.report.brands.flatMap((row) => row.competitor ? [row.competitor] : []);
  const [lookup, setLookup] = createSignal(false);
  const [selected, setSelected] = createSignal<string[]>([]);
  const [added, setAdded] = createSignal(0);
  const discover = mutation({
    run: (website: string) => discoverSocialAccounts({ path: { projectId: props.project }, body: { website } }),
  });
  const profiles = () => {
    if (!lookup()) return [{ network: network(), handle: handle().trim() }];
    return discover.answer()?.links.filter((item) => selected().includes(item.url)) ?? [];
  };
  const cost = () => profiles().reduce((sum, item) => sum + month(props.report.networks, item.network), 0);
  const tracked = (network: string, handle: string) => props.report.accounts.some((row) => row.network === network && row.handle === handle);
  const save = mutation({
    run: async (inputs: SocialAccountInput[]) => {
      const projectId = props.project;
      const ids: string[] = [];
      setAdded(0);
      for (const body of inputs) {
        const saved = original
          ? await updateSocialAccount({ path: { projectId, profileId: original.id }, body })
          : await addSocialAccount({ path: { projectId }, body });
        ids.push(saved.id);
        // A failure on the next account must not resubmit those already added.
        if (lookup()) {
          setAdded(ids.length);
          const item = discover.answer()?.links.find((one) => one.network === body.network && one.handle === body.handle);
          setSelected((urls) => urls.filter((url) => url !== item?.url));
        }
      }
      return ids;
    },
    onFailed: () => cache.invalidate(['site-data', 'social', props.project]),
    onDone: async (ids) => {
      await cache.invalidate(['site-data', 'social', props.project]);
      props.onSelect(ids.length === 1 ? ids[0] ?? '' : '');
      props.onClose();
    },
  });
  const ready = () => profiles().length > 0 && profiles().every((item) => item.handle) && (!competitor() || brand().trim());
  const saveLabel = () => {
    if (profiles().length > 1) return text('socialAddMany', { count: profiles().length });
    if (!original) return text('socialAdd');
    return text(original.paused ? 'socialEnable' : 'socialSave');
  };
  return (
    <Dialog title={text(original ? 'socialEdit' : 'socialAdd')} closeLabel={text('socialClose')} open
      onOpenChange={(open) => { if (!open && !save.working()) props.onClose(); }}>
      <div class={styles.setting}>
        <Show when={!original}>
          <Field label={text('socialMethod')}>
            {(field) => <NativeSelect id={field.id} disabled={save.working()} value={lookup() ? 'find' : 'enter'} choices={[
              { value: 'enter', label: text('socialEntry') }, { value: 'find', label: text('socialLookup') },
            ]} onPick={(value) => setLookup(value === 'find')} />}
          </Field>
        </Show>
        <Show when={lookup()}>
          <form class={styles.lookup} onSubmit={(event) => {
            event.preventDefault();
            setSelected([]);
            save.reset();
            discover.start(String(new FormData(event.currentTarget).get('site')).trim());
          }}>
            <Field label={text('socialWebsite')}>
              {(field) => <input id={field.id} required disabled={save.working()} name="site" type="text" inputmode="url" maxlength={2048} value={`https://${props.domain}`}
                onInput={() => { discover.reset(); setSelected([]); }} />}
            </Field>
            <button type="submit" disabled={save.working() || discover.working()}>{text(discover.working() ? 'socialDiscovering' : 'socialDiscover')}</button>
          </form>
          <ErrorMessage error={discover.error()} />
          <Show when={discover.answer()}>
            {(result) => (
              <Show when={result().links.length > 0} fallback={<p class={styles.muted}>{text('socialNoLinks')}</p>}>
                <fieldset class={styles.found}>
                  <legend>{text('socialChoose')}</legend>
                  <For each={result().links}>
                    {(item) => (
                      <label class="check">
                        <input type="checkbox" name="profile" value={item.url} checked={selected().includes(item.url)}
                          disabled={save.working() || tracked(item.network, item.handle)}
                          onChange={(event) => {
                            const include = event.currentTarget.checked;
                            setSelected((urls) => include ? [...urls, item.url] : urls.filter((url) => url !== item.url));
                          }} />
                        <span>{item.url}</span>
                        <Show when={tracked(item.network, item.handle)}><span class={styles.small}>{text('socialTracked')}</span></Show>
                      </label>
                    )}
                  </For>
                </fieldset>
              </Show>
            )}
          </Show>
        </Show>
        <form class={styles.setting} onSubmit={(event) => {
          event.preventDefault();
          if (!ready() || save.working()) return;
          save.start(profiles().map((item) => ({ network: item.network, handle: item.handle, competitor: competitor() ? brand().trim() : undefined })));
        }}>
          <Show when={!lookup()}>
            <Field label={text('socialNetwork')}>
              {(field) => <NativeSelect id={field.id} value={network()} onPick={setNetwork}
                choices={props.report.networks.map((one) => ({ value: one.network, label: one.title }))} />}
            </Field>
            <Field label={text('socialHandle')} help={handleHint(network())}>
              {(field) => <input id={field.id} aria-describedby={field.describedBy} required maxlength={2048} value={handle()} onInput={(event) => setHandle(event.currentTarget.value)} />}
            </Field>
          </Show>
          <Field label={text('socialBrand')}>
            {(field) => <NativeSelect id={field.id} value={competitor() ? 'competitor' : 'ours'} choices={[
              { value: 'ours', label: text('socialOurs') }, { value: 'competitor', label: text('socialCompetitor') },
            ]} onPick={(value) => setCompetitor(value === 'competitor')} />}
          </Field>
          <Show when={competitor()}>
            <Field label={text('socialBrandName')} help={text('socialBrandHelp')}>
              {(field) => <input id={field.id} aria-describedby={field.describedBy} required list="social-competitors" maxlength={100} value={brand()}
                onInput={(event) => setBrand(event.currentTarget.value)} />}
            </Field>
            <datalist id="social-competitors">
              <For each={knownBrands()}>{(name) => <option value={name} />}</For>
            </datalist>
          </Show>
          <Show when={profiles().length > 0}>
            <p class={styles.muted}>{text('socialMonthly', { amount: dollars(cost()) })}</p>
          </Show>
          <p class={styles.small}>{text('socialHistoryCost')}</p>
          <Show when={!props.report.connected}>
            <p class={styles.small}>{text('socialConnectNote')}</p>
          </Show>
          <ErrorMessage error={save.error()} />
          <Show when={lookup() && save.failed() && added() > 0}>
            <p class={styles.muted}>{text('socialPartial', { count: added() })}</p>
          </Show>
          <div class={styles.buttons}>
            <button class="primary" type="submit" disabled={!ready() || save.working()}>{saveLabel()}</button>
            <button type="button" disabled={save.working()} onClick={props.onClose}>{text('cancel')}</button>
          </div>
        </form>
      </div>
    </Dialog>
  );
}

export function Profile(props: AccountProps & { account: SocialAccount; onEdit: () => void; onStop: () => void }) {
  const cache = useCache();
  const [confirming, setConfirming] = createSignal(false);
  const path = () => ({ projectId: props.project, profileId: props.account.id });
  const refresh = mutation({
    run: () => refreshSocialAccount({ path: path() }),
    onDone: () => cache.invalidate(['site-data', 'social', props.project]),
  });
  const stop = mutation({
    run: () => removeSocialAccount({ path: path() }),
    onDone: () => {
      props.onStop();
      return cache.invalidate(['site-data', 'social', props.project]);
    },
  });
  const name = () => accountName(props.report.networks, props.account);
  const active = () => props.report.connected && props.report.dailyLimitMicros > props.report.reservedMicros && !props.report.halted && !props.account.paused;
  return (
    <section class={`panel ${styles.setting}`} aria-label={name()}>
      <div class={styles.sourceHead}>
        <h3>
          <Show when={safeUrl(props.account.url)} fallback={name()}>
            {(url) => <a class="text-link" href={url()} target="_blank" rel="noopener noreferrer">{name()}</a>}
          </Show>
        </h3>
        <span>{props.account.name}</span>
        <span class={styles.small}>{props.account.competitor ?? text('socialOurs')}</span>
        <Show when={props.account.paused}><span>{text('socialPaused')}</span></Show>
      </div>
      <div class={styles.buttons}>
        <span class={styles.small}>
          {props.account.lastSuccess ? text('socialLastRead', { when: displayTime(props.account.lastSuccess) }) : text('socialWaiting')}
        </span>
        <Show when={props.account.lastAttempt && props.account.lastAttempt !== props.account.lastSuccess}>
          <span class={styles.small}>{text('socialLastAttempt', { when: displayTime(props.account.lastAttempt ?? null) })}</span>
        </Show>
        <span class={styles.small}>{text('socialMonthly', { amount: dollars(month(props.report.networks, props.account.network)) })}</span>
      </div>
      <Show when={props.account.error}>{(error) => <p class="notice error">{error()}</p>}</Show>
      <Show when={props.canManage}>
        <div class={styles.buttons}>
          <button type="button" disabled={!active() || refresh.working() || stop.working()} onClick={() => refresh.start()}>{text('socialRefresh')}</button>
          <button type="button" onClick={props.onEdit}>{text('socialEdit')}</button>
          <button type="button" class="text-button" onClick={() => setConfirming(true)}>{text('socialStop')}</button>
          <Show when={refresh.succeeded()}><span role="status">{text('socialQueued')}</span></Show>
        </div>
        <span class={styles.small}>{text('socialRefreshNote')}</span>
        <ErrorMessage error={refresh.error()} />
        <Dialog title={text('socialStopTitle', { handle: props.account.handle })} description={text('socialStopNote')} open={confirming()}
          closeLabel={text('socialClose')} onOpenChange={setConfirming}>
          <ErrorMessage error={stop.error()} />
          <div class={styles.buttons}>
            <button type="button" disabled={stop.working()} onClick={() => setConfirming(false)}>{text('cancel')}</button>
            <button type="button" disabled={stop.working()} onClick={() => stop.start()}>{text('socialStop')}</button>
          </div>
        </Dialog>
      </Show>
    </section>
  );
}
