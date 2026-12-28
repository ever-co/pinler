// SPDX-License-Identifier: Apache-2.0
import { createMayChange, ForEditors } from '@ever-pinler/contract-feature/view';
import { ErrorMessage, Source } from '@ever-pinler/kit-ui';
import {
  type ProductProfile,
  type ProductProfileInput,
  refreshRepositoryFacts,
  saveProductProfile,
} from '@ever-pinler/runtime-api-client/api';
import { mutation, type Query, useCache } from '@ever-pinler/runtime-data';
import { displayTime } from '@ever-pinler/runtime-strings';
import { createSignal, For, Show, untrack } from 'solid-js';
import { displayDate, kindLabel, type Pricing, pricingLabel, pricingModels, type ProductKind, productKinds } from './labels.ts';
import { keyOf } from './parts.tsx';
import styles from './submissions.module.css';
import { text } from './texts/texts.ts';

function readInput(form: HTMLFormElement): ProductProfileInput {
  const fields = new FormData(form);
  const value = (name: string) => String(fields.get(name) ?? '').trim();
  const optional = (name: string) => value(name) || null;
  return {
    name: value('name'),
    kind: productKinds.find((kind) => kind === value('kind')) ?? 'other',
    pricing: pricingModels.find((pricing) => pricing === value('pricing')) ?? 'open-source',
    summary: value('summary'),
    description: value('description'),
    websiteUrl: optional('websiteUrl'),
    repositoryUrl: optional('repositoryUrl'),
    license: optional('license'),
    openSource: fields.get('openSource') === 'on',
    categories: value('categories')
      .split(',')
      .map((item) => item.trim())
      .filter(Boolean)
      .slice(0, 12),
  };
}

function Optional(props: { words?: string }) {
  return <span class="optional">{props.words ?? text('optional')}</span>;
}

function ProfileForm(props: {
  profile: ProductProfile | null;
  working: boolean;
  error: unknown;
  onSave: (input: ProductProfileInput) => void;
  onCancel?: () => void;
}) {
  // The fields start from the saved profile and then belong to the person: nothing read later writes over them.
  const saved = untrack(() => props.profile);
  const kind: ProductKind = saved?.kind ?? 'mcp-server';
  const pricing: Pricing = saved?.pricing ?? 'open-source';
  return (
    <form
      class={styles.form}
      onSubmit={(event) => {
        event.preventDefault();
        props.onSave(readInput(event.currentTarget));
      }}
    >
      <div class="form-row">
        <label>
          {text('productName')}
          <input name="name" required maxlength={160} value={saved?.name ?? ''} />
        </label>
        <label>
          {text('kind')}
          <select name="kind">
            <For each={productKinds}>{(id) => <option value={id} selected={id === kind}>{kindLabel(id)}</option>}</For>
          </select>
        </label>
        <label>
          {text('pricing')}
          <select name="pricing">
            <For each={pricingModels}>{(id) => <option value={id} selected={id === pricing}>{pricingLabel(id)}</option>}</For>
          </select>
        </label>
      </div>
      <label>
        {text('summary')}
        <input name="summary" required maxlength={500} value={saved?.summary ?? ''} placeholder={text('summaryExample')} />
      </label>
      <label>
        {text('description')}
        <textarea name="description" required maxlength={2000} rows={4} value={saved?.description ?? ''} />
      </label>
      <div class="form-row">
        <label>
          {text('website')} <Optional />
          <input name="websiteUrl" type="url" pattern="https://.*" value={saved?.websiteUrl ?? ''} placeholder={text('addressExample')} />
        </label>
        <label>
          {text('repository')} <Optional />
          <input
            name="repositoryUrl"
            type="url"
            pattern="https://github\.com/[^\/]+/[^\/]+/?"
            value={saved?.repositoryUrl ?? ''}
            placeholder={text('repositoryExample')}
          />
        </label>
      </div>
      <div class="form-row">
        <label>
          {text('licence')} <Optional />
          <input name="license" maxlength={80} value={saved?.license ?? ''} placeholder={text('licenceExample')} />
        </label>
        <label>
          {text('categories')} <Optional words={text('commaSeparated')} />
          <input name="categories" value={saved?.categories.join(', ') ?? ''} placeholder={text('categoriesExample')} />
        </label>
      </div>
      <label class="check">
        <input name="openSource" type="checkbox" checked={saved?.openSource ?? true} />
        {text('openSource')}
      </label>
      <ErrorMessage error={props.error} />
      <div class={`actions ${styles.actions}`}>
        <button type="submit" class="primary" disabled={props.working}>
          {props.working ? text('saving') : text('saveProfile')}
        </button>
        <Show when={props.onCancel}>
          {(cancel) => (
            <button type="button" class="text-button" onClick={() => cancel()()}>
              {text('cancel')}
            </button>
          )}
        </Show>
      </div>
    </form>
  );
}

const orUnknown = (value: number | null | undefined) => (value === null || value === undefined ? text('unknown') : String(value));

function RepositoryFacts(props: { project: string; profile: ProductProfile }) {
  const cache = useCache();
  const facts = mutation({
    run: () => refreshRepositoryFacts({ path: { id: props.project } }),
    onDone: () => cache.invalidate(keyOf(props.project)),
  });
  const readLabel = () => {
    if (facts.working()) return text('readingGitHub');
    if (props.profile.facts) return text('readGitHubAgain');
    return text('readGitHubFacts');
  };
  return (
    <div class={styles.facts}>
      <Show when={props.profile.facts} fallback={<ForEditors><p class={styles.muted}>{text('readFactsNote')}</p></ForEditors>}>
        {(found) => (
          <dl class="metadata">
            <div>
              <dt>{text('stars')}</dt>
              <dd>{orUnknown(found().stars)}</dd>
            </div>
            <div>
              <dt>{text('licence')}</dt>
              <dd>{found().license ?? text('noLicence')}</dd>
            </div>
            <div>
              <dt>{text('releases')}</dt>
              <dd>{orUnknown(found().releaseCount)}</dd>
            </div>
            <div>
              <dt>{text('created')}</dt>
              <dd>{displayDate(found().createdAt)}</dd>
            </div>
          </dl>
        )}
      </Show>
      <div class={`actions ${styles.actions}`}>
        <ForEditors>
          <button type="button" disabled={facts.working()} onClick={() => facts.start()}>
            {readLabel()}
          </button>
        </ForEditors>
        <Show when={props.profile.factsReadAt}>{(when) => <small>{text('factsReadAt', { when: displayTime(when()) })}</small>}</Show>
      </div>
      <ErrorMessage error={facts.error()} />
    </div>
  );
}

function ProfileView(props: { project: string; profile: ProductProfile }) {
  const line = () => {
    const words = text('profileLine', { kind: kindLabel(props.profile.kind), revision: props.profile.revision });
    if (!props.profile.categories.length) return words;
    return text('profileCategories', { line: words, categories: props.profile.categories.join(', ') });
  };
  return (
    <div class={styles.profile}>
      <div>
        <p>{props.profile.summary}</p>
        <p class={styles.muted}>{line()}</p>
        <div class={styles.links}>
          <Source raw={props.profile.websiteUrl ?? undefined} />
          <Source raw={props.profile.repositoryUrl ?? undefined} />
        </div>
      </div>
      <Show when={props.profile.repositoryUrl}>
        <RepositoryFacts project={props.project} profile={props.profile} />
      </Show>
    </div>
  );
}

/**
 * The product every entry is built from: shown under its name, edited, or written for the first time. On a page that
 * has the title of the panel already, the form for the first time needs none.
 */
export function ProfilePanel(props: { project: string; profile: Query<ProductProfile | null>; ownPage?: boolean }) {
  const cache = useCache();
  const [editing, setEditing] = createSignal(false);
  const save = mutation({
    run: (input: ProductProfileInput) => saveProductProfile({ path: { id: props.project }, body: input }),
    onDone: async () => {
      setEditing(false);
      await cache.invalidate(keyOf(props.project));
    },
  });
  const saved = () => props.profile.data() ?? null;
  const mayChange = createMayChange();
  const isMissing = () => props.profile.succeeded() && !saved();
  const open = () => mayChange() && (editing() || isMissing());
  const title = () => {
    const profile = saved();
    if (!profile) return props.ownPage ? undefined : text('profile');
    return editing() ? text('editProfile') : profile.name;
  };
  return (
    <section class="panel" aria-label={text('profile')}>
      <Show when={title()}>
        {(words) => (
          <div class="panel-title">
            <h2>{words()}</h2>
            <Show when={mayChange() && !open()}>
              <button type="button" class="text-button" onClick={() => setEditing(true)}>
                {text('editProfile')}
              </button>
            </Show>
          </div>
        )}
      </Show>
      <ErrorMessage error={props.profile.error()} />
      <Show when={props.profile.loading()}>
        <p role="status">{text('loadingProfile')}</p>
      </Show>
      <Show when={isMissing()}>
        <ForEditors first>
          <p class={styles.intro}>{text('profileIntro')}</p>
        </ForEditors>
      </Show>
      <Show when={open()}>
        <ProfileForm
          profile={saved()}
          working={save.working()}
          error={save.error()}
          onSave={(input) => save.start(input)}
          onCancel={saved() ? () => setEditing(false) : undefined}
        />
      </Show>
      <Show when={!open() && saved()}>{(profile) => <ProfileView project={props.project} profile={profile()} />}</Show>
    </section>
  );
}
