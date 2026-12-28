// SPDX-License-Identifier: Apache-2.0
// Whom the page of a pitch names: addresses to send to, authors, and pages with a way to reach them.
import { ForEditors } from '@ever-pinler/contract-feature/view';
import { ErrorMessage, LoadingRows } from '@ever-pinler/kit-ui';
import { type ContactPoint, listProspectContacts, refreshProspectContacts } from '@ever-pinler/runtime-api-client/api';
import { mutation, query, useCache } from '@ever-pinler/runtime-data';
import { displayTime, safeUrl } from '@ever-pinler/runtime-strings';
import { For, Show } from 'solid-js';
import { focusWhenShown } from './focus.ts';
import { keys } from './keys.ts';
import styles from './mentions.module.css';
import { contactLabel, contactsLine, shortAddress } from './pitches.ts';
import own from './pitches.module.css';
import { text } from './texts/texts.ts';

const isPage = ({ kind }: ContactPoint) => kind === 'author-page' || kind === 'contact-page';

function ContactValue(props: { point: ContactPoint }) {
  const address = () => (isPage(props.point) ? safeUrl(props.point.value) : undefined);
  return (
    <Show when={address()} fallback={<span>{props.point.value}</span>}>
      {(link) => (
        <a class="text-link" href={link()} target="_blank" rel="noopener noreferrer">
          {shortAddress(link())}
        </a>
      )}
    </Show>
  );
}

interface ContactProps {
  point: ContactPoint;
  /** The pitch goes to this address. */
  chosen: boolean;
  disabled: boolean;
  onUse: (address: string) => void;
}

function ContactAction(props: ContactProps) {
  return (
    <Show when={props.point.kind === 'email'}>
      <Show when={!props.chosen} fallback={<span class={styles.small}>{text('goesHere')}</span>}>
        <ForEditors>
          <button
            type="button"
            class="text-button"
            disabled={props.disabled}
            aria-label={text('sendToAddress', { address: props.point.value })}
            onClick={() => props.onUse(props.point.value)}
          >
            {text('sendToThis')}
          </button>
        </ForEditors>
      </Show>
    </Show>
  );
}

function Contact(props: ContactProps) {
  return (
    <li>
      <div>
        <span class={own.point}>
          <span class={styles.kind}>{contactLabel(props.point.kind)}</span>
          <ContactValue point={props.point} />
          <Show when={props.point.role}>
            <span class={styles.tag} title={text('sharedMailboxNote')}>
              {text('sharedMailbox')}
            </span>
          </Show>
        </span>
        <Show when={props.point.label}>{(label) => <span class={styles.small}>{text('shownAs', { label: label() })}</span>}</Show>
        <Show when={safeUrl(props.point.page)}>
          {(page) => (
            <span class={styles.small}>
              {text('foundOn')}{' '}
              <a href={page()} target="_blank" rel="noopener noreferrer">
                {shortAddress(page())}
              </a>
            </span>
          )}
        </Show>
      </div>
      <ContactAction {...props} />
    </li>
  );
}

interface ContactsProps {
  project: string;
  prospect: string;
  recipient: string | null;
  disabled: boolean;
  /** An address was just chosen, and the button that chose it is gone. */
  focus: boolean;
  onUse: (address: string) => void;
}

/** Nothing is read until a person asks: the page and the contact page of its site, no more. */
export function Contacts(props: ContactsProps) {
  const cache = useCache();
  const place = () => ({ id: props.project, prospectId: props.prospect });
  const contacts = query(() => ({
    key: keys.contacts(props.project, props.prospect),
    read: (signal) => listProspectContacts({ path: place(), signal }),
  }));
  const refresh = mutation({
    run: () => refreshProspectContacts({ path: place() }),
    onDone: (found) => cache.write(keys.contacts(props.project, props.prospect), found),
  });
  const label = () => {
    if (refresh.working()) return text('reading');
    return contacts.data()?.state ? text('readAgain') : text('findContacts');
  };
  const line = () => {
    const found = contacts.data();
    return found ? contactsLine(found) : undefined;
  };
  const points = () => contacts.data()?.contacts ?? [];
  return (
    <div class={own.section}>
      <h3 ref={focusWhenShown(() => props.focus)} tabindex={-1}>
        {text('contacts')}
      </h3>
      <ErrorMessage error={contacts.error()} />
      <Show when={contacts.loading()}>
        <LoadingRows label={text('loadingContacts')} rows={2} />
      </Show>
      <Show when={line()}>{(words) => <p class={own.quiet}>{words()}</p>}</Show>
      <Show when={points().length > 0}>
        <ul class={styles.boxed} aria-label={text('contactsShown')}>
          <For each={points()} keyed={(point) => `${point.kind} ${point.value}`}>
            {(point) => (
              <Contact point={point()} chosen={point().value === props.recipient} disabled={props.disabled} onUse={props.onUse} />
            )}
          </For>
        </ul>
      </Show>
      <div class={styles.actions}>
        <ForEditors>
          <button type="button" class="quiet" disabled={refresh.working()} onClick={() => refresh.start()}>
            {label()}
          </button>
        </ForEditors>
        <Show when={contacts.data()?.checkedAt}>
          {(at) => <span class={styles.small}>{text('readOn', { time: displayTime(at()) })}</span>}
        </Show>
      </div>
      <ErrorMessage error={refresh.error()} />
    </div>
  );
}
