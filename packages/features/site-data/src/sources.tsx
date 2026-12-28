// SPDX-License-Identifier: Apache-2.0
import type { SectionProps } from '@ever-pinler/contract-feature';
import { createMayChange, ForOwners } from '@ever-pinler/contract-feature/view';
import { ErrorMessage, Field, Icon, type IconName, Status } from '@ever-pinler/kit-ui';
import {
  connectSiteData,
  disconnectSiteData,
  getSiteDataBrandTerms,
  getSiteDataStatus,
  listSiteDataProperties,
  type ScopeView,
  type SiteDataConnectionStatusView,
  type SiteDataDaysView,
  type SiteDataSourceView,
  saveSiteDataBrandTerms,
} from '@ever-pinler/runtime-api-client/api';
import { mutation, query, useCache } from '@ever-pinler/runtime-data';
import { createSignal, For, Show } from 'solid-js';
import { countOf, cutDays, dayOf, nameOf, readSources } from './parts.tsx';
import styles from './site-data.module.css';
import { text } from './texts/texts.ts';

const stateColours: Record<string, string> = { ready: 'ready', first_import: 'running', refused: 'failed', off: 'queued' };

/** The state of the account of a source, drawn as the state of a run: green when it works, red when refused, grey else. */
const accountColours: Record<string, string> = { works: 'ready', refused: 'failed' };

/** The first kind of data a source gives names its icon. */
const sourceIcons: Record<string, IconName> = { search: 'search', index: 'files', visits: 'chart-line' };

const isUsable = (source: SiteDataSourceView) => source.on && ['works', 'unchecked'].includes(source.account.state);

/** Whether a property holds more than the site of a project: a domain the project stands below. */
const isWider = (scope: ScopeView, site: string) => scope.kind === 'domain' && scope.value !== site;

function readStatus(project: () => string) {
  return query(() => ({
    key: ['site-data', 'status', project()],
    read: (signal) => getSiteDataStatus({ path: { projectId: project() }, signal }),
    poll: (data) => (data?.connections.some(({ days }) => days.some(({ import: running }) => running && ['waiting', 'running'].includes(running.state))) ? 3000 : false),
  }));
}

/** What is stored of one kind of data, and the import under way. */
function Days(props: { days: SiteDataDaysView }) {
  const running = () => {
    const found = props.days.import;
    return found && ['waiting', 'running'].includes(found.state) ? found : undefined;
  };
  const stored = () => {
    const { read, cut, failed, oldest, newest } = props.days;
    const parts = [text('daysRead', { count: read, data: nameOf('gives', props.days.data) })];
    if (oldest && newest) parts.push(text('daysSpan', { from: dayOf(oldest), to: dayOf(newest) }));
    if (cut > 0) parts.push(cutDays(props.days.data, cut));
    if (failed > 0) parts.push(text('daysFailed', { count: failed }));
    return parts.join(', ');
  };
  return (
    <div class={styles.days}>
      <p>{stored()}</p>
      <Show when={running()}>
        {(found) => (
          <div class={styles.progress}>
            <span>{text('importing', { kind: nameOf('state', `import.${found().kind}`), done: countOf(found().daysDone), total: countOf(found().daysTotal) })}</span>
            <progress max={found().daysTotal} value={found().daysDone} aria-label={text('importProgress')} />
          </div>
        )}
      </Show>
    </div>
  );
}

function Connected(props: { project: string; source: SiteDataSourceView; status?: SiteDataConnectionStatusView }) {
  const cache = useCache();
  const disconnect = mutation({
    run: () => disconnectSiteData({ path: { projectId: props.project, pluginId: props.source.pluginId }, query: { erase: false } }),
    onSettled: () => cache.invalidate(['site-data']),
  });
  const connection = () => props.status?.connection ?? props.source.connection;
  const accountLabel = () => {
    const id = connection()?.accountId;
    return id ? props.source.moreAccounts.find((account) => account.id === id)?.label : undefined;
  };
  return (
    <Show when={connection()}>
      {(found) => (
        <>
          <ForOwners>
            <div class={`actions ${styles.rowAction}`}>
              <button type="button" disabled={disconnect.working()} onClick={() => disconnect.start()}>
                {text('disconnect')}
              </button>
            </div>
          </ForOwners>
          <div class={styles.connection}>
            <p class={styles.property}>
              <span>{found().propertyLabel}</span>
              <Status status={stateColours[found().state] ?? found().state} label={nameOf('state', found().state)} />
            </p>
            <Show when={isWider(found().scope, found().siteHost)}>
              <p class={styles.muted}>{text('onlySite', { site: found().siteHost })}</p>
            </Show>
            <Show when={accountLabel()}>{(label) => <p class={styles.muted}>{text('readsWith', { label: label() })}</p>}</Show>
            <Show when={found().reason}>{(reason) => <p class="notice error">{reason()}</p>}</Show>
            <For each={props.status?.days ?? []}>{(days) => <Days days={days} />}</For>
            <ForOwners>
              <p class={styles.small}>{text('disconnectNote')}</p>
            </ForOwners>
            <ErrorMessage error={disconnect.error()} />
          </div>
        </>
      )}
    </Show>
  );
}

function Picker(props: { project: string; domain: string; source: SiteDataSourceView }) {
  const cache = useCache();
  const [open, setOpen] = createSignal(false);
  const [chosen, setChosen] = createSignal('');
  // Empty: the first account of the workspace.
  const [account, setAccount] = createSignal('');
  const accountId = () => account() || undefined;
  const path = () => ({ projectId: props.project, pluginId: props.source.pluginId });
  const properties = query(() => ({
    key: ['site-data', 'properties', props.project, props.source.pluginId, account()],
    read: (signal) => listSiteDataProperties({ path: path(), query: { accountId: accountId() }, signal }),
    when: open(),
  }));
  const connect = mutation({
    run: (property: string) => connectSiteData({ path: path(), body: { property, accountId: accountId() } }),
    onDone: () => cache.invalidate(['site-data']),
  });
  const firstAccount = () => props.source.account.label ?? text('firstAccount');
  return (
    <Show
      when={open()}
      fallback={
        <div class={`actions ${styles.rowAction}`}>
          <button type="button" onClick={() => setOpen(true)}>
            {text('chooseProperty')}
          </button>
        </div>
      }
    >
      <form
        class={styles.picker}
        onSubmit={(event) => {
          event.preventDefault();
          if (chosen()) connect.start(chosen());
        }}
      >
        <Show when={props.source.moreAccounts.length > 0}>
          <Field label={text('accountOf', { source: props.source.title })}>
            {(control) => (
              <select
                id={control.id}
                value={account()}
                aria-describedby={control.describedBy}
                onChange={(event) => {
                  setAccount(event.currentTarget.value);
                  setChosen('');
                }}
              >
                <option value="">{firstAccount()}</option>
                <For each={props.source.moreAccounts}>{(more) => <option value={more.id}>{more.label}</option>}</For>
              </select>
            )}
          </Field>
        </Show>
        <fieldset>
          <legend>{text('propertyOf', { source: props.source.title })}</legend>
          <Show when={properties.data()} fallback={<p class={styles.muted}>{text('readingProperties')}</p>}>
            {(found) => (
              <Show when={found().properties.length > 0} fallback={<p class={styles.muted}>{text('noProperties')}</p>}>
                <For each={found().properties}>
                  {(property) => (
                    <label class="check">
                      <input type="radio" name="property" value={property.id} disabled={!property.coversProject} onChange={() => setChosen(property.id)} />
                      <span>
                        {property.label}
                        <Show when={!property.coversProject}>
                          <span class={styles.hint}>{text('otherSite')}</span>
                        </Show>
                        <Show when={property.coversProject && isWider(property.scope, props.domain)}>
                          <span class={styles.hint}>{text('onlySite', { site: props.domain })}</span>
                        </Show>
                      </span>
                    </label>
                  )}
                </For>
              </Show>
            )}
          </Show>
        </fieldset>
        <ErrorMessage error={properties.error() ?? connect.error()} />
        <div class="actions">
          <button type="submit" class="primary" disabled={!chosen() || connect.working()}>
            {text('connect')}
          </button>
          <button type="button" onClick={() => setOpen(false)}>
            {text('cancel')}
          </button>
        </div>
      </form>
    </Show>
  );
}

function Source(props: { project: string; domain: string; source: SiteDataSourceView; status?: SiteDataConnectionStatusView }) {
  const gives = () => props.source.gives.map((kind) => nameOf('gives', kind)).join(', ');
  const account = () => props.source.account;
  const icon = () => sourceIcons[props.source.gives[0] ?? ''] ?? 'plug';
  return (
    <li class={styles.source}>
      <span class={styles.sourceMark} aria-hidden="true">
        <Icon name={icon()} />
      </span>
      <div class={styles.sourceText}>
        <div class={styles.sourceHead}>
          <h3>{props.source.title}</h3>
          <Show when={props.source.on} fallback={<Status status="queued" label={text('pluginOff')} />}>
            <Status status={accountColours[account().state] ?? 'queued'} label={nameOf('account', account().state)} />
          </Show>
        </div>
        <p class={styles.oneLine} title={props.source.summary}>
          {props.source.summary}
        </p>
        <Show when={gives()}>
          <p class={styles.small}>{text('gives', { kinds: gives() })}</p>
        </Show>
      </div>
      <Show when={account().refusal}>{(refusal) => <p class={`notice error ${styles.wide}`}>{refusal()}</p>}</Show>
      <Show
        when={props.source.connection}
        fallback={
          <Show
            when={isUsable(props.source)}
            fallback={
              <Show when={props.source.connectLink}>
                {(link) => (
                  <ForOwners>
                    <div class={`actions ${styles.rowAction}`}>
                      <a class="button-link" href={link().address}>
                        {nameOf('account', `link.${link().kind}`)}
                      </a>
                    </div>
                  </ForOwners>
                )}
              </Show>
            }
          >
            {/* Only an owner connects a property. The list names every site of the account, also those of other customers. */}
            <ForOwners>
              <Picker project={props.project} domain={props.domain} source={props.source} />
            </ForOwners>
          </Show>
        }
      >
        <Connected project={props.project} source={props.source} status={props.status} />
      </Show>
    </li>
  );
}

function BrandTerms(props: { project: string }) {
  const mayChange = createMayChange('owner');
  const cache = useCache();
  const terms = query(() => ({
    key: ['site-data', 'brand-terms', props.project],
    read: (signal) => getSiteDataBrandTerms({ path: { projectId: props.project }, signal }),
  }));
  const save = mutation({
    run: (given: string[]) => saveSiteDataBrandTerms({ path: { projectId: props.project }, body: { terms: given } }),
    onDone: () => cache.invalidate(['site-data']),
  });
  return (
    <section class="panel" id="brand-terms" aria-labelledby="brand-terms-title">
      <h2 class={styles.heading} id="brand-terms-title">
        {text('brandTermsTitle')}
      </h2>
      <p class={styles.muted}>{text('brandTermsNote')}</p>
      <Show when={terms.data()}>
        {(found) => (
          <Show when={mayChange()} fallback={<p>{found().terms.join(', ')}</p>}>
            <form
              class={styles.terms}
              onSubmit={(event) => {
                event.preventDefault();
                const written = String(new FormData(event.currentTarget).get('terms') ?? '');
                save.start(written.split('\n').map((term) => term.trim()).filter((term) => term !== ''));
              }}
            >
              <label>
                {text('brandTerms')}
                <span class={styles.hint}>{found().madeFromProject ? text('termsMade') : text('termsOwn')}</span>
                <textarea name="terms" rows={4} value={found().terms.join('\n')} />
              </label>
              <div class="actions">
                <button type="submit" disabled={save.working()}>
                  {text('saveTerms')}
                </button>
                <Show when={save.succeeded()}>
                  <span class={styles.muted}>{text('termsSaved')}</span>
                </Show>
              </div>
            </form>
          </Show>
        )}
      </Show>
      <ErrorMessage error={terms.error() ?? save.error()} />
    </section>
  );
}

/** Where the figures come from: each source with its account, the property of this project, and what is stored. */
export default function Sources(props: SectionProps) {
  const isOwner = createMayChange('owner');
  const sources = readSources(() => props.project.id);
  const status = readStatus(() => props.project.id);
  const statusOf = (pluginId: string) => status.data()?.connections.find(({ connection }) => connection.pluginId === pluginId);
  return (
    <div class={styles.page}>
      <ErrorMessage error={sources.error() ?? status.error()} />
      <section class="panel" aria-labelledby="sources-title">
        <h2 class={styles.heading} id="sources-title">
          {text('sourcesTitle')}
        </h2>
        <p class={styles.muted}>
          {text('sourcesNote')}
          <Show when={!isOwner()}> {text('ownersConnect')}</Show>
        </p>
        <Show when={sources.data()}>
          {(found) => (
            <Show when={found().sources.length > 0} fallback={<p class={styles.muted}>{text('noSources')}</p>}>
              <ul class={styles.sources}>
                <For each={found().sources}>
                  {(source) => <Source project={props.project.id} domain={props.project.domain} source={source} status={statusOf(source.pluginId)} />}
                </For>
              </ul>
            </Show>
          )}
        </Show>
      </section>
      <BrandTerms project={props.project.id} />
    </div>
  );
}
