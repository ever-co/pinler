// SPDX-License-Identifier: Apache-2.0
import { ForEditors } from '@ever-pinler/contract-feature/view';
import { ErrorMessage } from '@ever-pinler/kit-ui';
import {
  addLocalListing,
  type BusinessDetails,
  checkLocalListings,
  getLocalListings,
  type LocalListing,
  type LocalListings,
  removeLocalListing,
  saveBusinessDetails,
} from '@ever-pinler/runtime-api-client/api';
import { mutation, query, useCache } from '@ever-pinler/runtime-data';
import { createSignal, For, Show, untrack } from 'solid-js';
import { businessLine, displayDate, listingState, monogramOf } from './labels.ts';
import { keyOf, OutLink } from './parts.tsx';
import styles from './submissions.module.css';
import { text } from './texts/texts.ts';

function readBusiness(form: HTMLFormElement): BusinessDetails {
  const fields = new FormData(form);
  const value = (name: string) => String(fields.get(name) ?? '').trim();
  const optional = (name: string) => value(name) || null;
  return {
    name: value('name'),
    street: value('street'),
    city: value('city'),
    region: optional('region'),
    postalCode: optional('postalCode'),
    country: optional('country'),
    phone: value('phone'),
  };
}

function BusinessForm(props: { business: BusinessDetails | null; working: boolean; onSave: (input: BusinessDetails) => void; onCancel?: () => void }) {
  // The fields start from the saved details and then belong to the person.
  const saved = untrack(() => props.business);
  return (
    <form
      class={styles.form}
      onSubmit={(event) => {
        event.preventDefault();
        props.onSave(readBusiness(event.currentTarget));
      }}
    >
      <div class="form-row">
        <label>
          {text('businessName')}
          <input name="name" required maxlength={200} value={saved?.name ?? ''} />
        </label>
        <label>
          {text('businessPhone')}
          <input name="phone" type="tel" required minlength={6} maxlength={40} value={saved?.phone ?? ''} />
        </label>
      </div>
      <div class="form-row">
        <label>
          {text('businessStreet')}
          <input name="street" required maxlength={200} value={saved?.street ?? ''} />
        </label>
        <label>
          {text('businessCity')}
          <input name="city" required maxlength={120} value={saved?.city ?? ''} />
        </label>
      </div>
      <div class="form-row">
        <label>
          {text('businessRegion')} <span class="optional">{text('optional')}</span>
          <input name="region" maxlength={120} value={saved?.region ?? ''} />
        </label>
        <label>
          {text('businessPostalCode')} <span class="optional">{text('optional')}</span>
          <input name="postalCode" maxlength={20} value={saved?.postalCode ?? ''} />
        </label>
        <label>
          {text('businessCountry')} <span class="optional">{text('optional')}</span>
          <input name="country" maxlength={80} value={saved?.country ?? ''} />
        </label>
      </div>
      <div class="actions">
        <button type="submit" class="primary" disabled={props.working}>
          {text('saveBusiness')}
        </button>
        <Show when={props.onCancel}>
          {(cancel) => (
            <button type="button" onClick={() => cancel()()}>
              {text('cancel')}
            </button>
          )}
        </Show>
      </div>
    </form>
  );
}

function ListingRow(props: { listing: LocalListing; busy: boolean; onRemove: () => void }) {
  return (
    <li class={styles.item}>
      <span class={styles.mark} aria-hidden="true">
        {monogramOf(props.listing.site)}
      </span>
      <div class={styles.itemBody}>
        <h3>
          <OutLink href={props.listing.url}>{props.listing.site}</OutLink>
        </h3>
        <p class={styles.muted}>{listingState(props.listing)}</p>
        <Show when={props.listing.checkedAt}>{(at) => <p class={styles.muted}>{text('listingReadOn', { day: displayDate(at()) })}</p>}</Show>
      </div>
      <ForEditors>
        <div class={styles.itemControls}>
          <button type="button" class="text-button" disabled={props.busy} onClick={() => props.onRemove()}>
            {text('stopFollowing')}
          </button>
        </div>
      </ForEditors>
    </li>
  );
}

/**
 * The business on local directories: its name, address and phone number, the listings the person added with what
 * each page showed, and the local directories where the person can still add it.
 */
export function LocalListingsPanel(props: { project: string }) {
  const cache = useCache();
  const [editing, setEditing] = createSignal(false);
  const key = () => keyOf(props.project, 'local-listings');
  const view = query(() => ({
    key: key(),
    read: (signal) => getLocalListings({ path: { id: props.project }, signal }),
  }));
  const show = (found: LocalListings) => cache.write(key(), found);
  const save = mutation({
    run: (body: BusinessDetails) => saveBusinessDetails({ path: { id: props.project }, body }),
    onDone: (found) => {
      show(found);
      setEditing(false);
    },
  });
  const add = mutation({
    run: (url: string) => addLocalListing({ path: { id: props.project }, body: { url } }),
    onDone: show,
  });
  const check = mutation({
    run: () => checkLocalListings({ path: { id: props.project } }),
    onDone: show,
  });
  const remove = mutation({
    run: (listingId: string) => removeLocalListing({ path: { id: props.project, listingId } }),
    onDone: show,
  });
  const busy = () => add.working() || check.working() || remove.working();
  const error = () => view.error() ?? save.error() ?? add.error() ?? check.error() ?? remove.error();
  return (
    <section class="panel" aria-label={text('localTitle')}>
      <p class={styles.intro}>{text('localIntro')}</p>
      <ErrorMessage error={error()} />
      <Show when={view.data()}>
        {(found) => (
          <>
            <Show
              when={!editing() && found().business}
              fallback={
                <ForEditors first>
                  <BusinessForm
                    business={found().business}
                    working={save.working()}
                    onSave={(body) => save.start(body)}
                    onCancel={found().business ? () => setEditing(false) : undefined}
                  />
                </ForEditors>
              }
            >
              {(business) => (
                <div class={`${styles.row} ${styles.settings}`}>
                  <p class={styles.muted}>{businessLine(business())}</p>
                  <ForEditors>
                    <div class={`actions ${styles.actions}`}>
                      <button type="button" onClick={() => setEditing(true)}>
                        {text('editBusiness')}
                      </button>
                      <button
                        type="button"
                        disabled={busy() || found().listings.length === 0}
                        onClick={() => check.start(undefined)}
                      >
                        {text('checkListings')}
                      </button>
                    </div>
                  </ForEditors>
                </div>
              )}
            </Show>
            <Show when={found().listings.length > 0}>
              <div class={styles.listHead}>
                <h2>{text('listings', { count: found().listings.length })}</h2>
              </div>
              <ul class={styles.items}>
                <For each={found().listings}>{(listing) => <ListingRow listing={listing} busy={busy()} onRemove={() => remove.start(listing.id)} />}</For>
              </ul>
            </Show>
            <Show when={found().business}>
              <ForEditors>
                <form
                  class={styles.addListing}
                  onSubmit={(event) => {
                    event.preventDefault();
                    const form = event.currentTarget;
                    const url = String(new FormData(form).get('url') ?? '').trim();
                    add.start(url);
                    form.reset();
                  }}
                >
                  <label>
                    {text('listingAddress')}
                    <input name="url" type="url" required pattern="https://.*" placeholder={text('addressExample')} />
                  </label>
                  <button type="submit" disabled={busy()}>
                    {text('addListing')}
                  </button>
                </form>
              </ForEditors>
            </Show>
            <Show when={found().toAdd.length > 0}>
              <div class={styles.listHead}>
                <h2>{text('stillToAdd')}</h2>
              </div>
              <p class={styles.muted}>{text('notListedNote')}</p>
              <ul class={styles.items}>
                <For each={found().toAdd}>
                  {(directory) => (
                    <li class={styles.item}>
                      <span class={styles.mark} aria-hidden="true">
                        {monogramOf(directory.name)}
                      </span>
                      <div class={styles.itemBody}>
                        <h3>{directory.name}</h3>
                      </div>
                      <div class={styles.itemControls}>
                        <OutLink href={directory.url}>{text('addTheBusiness')}</OutLink>
                      </div>
                    </li>
                  )}
                </For>
              </ul>
            </Show>
          </>
        )}
      </Show>
    </section>
  );
}
