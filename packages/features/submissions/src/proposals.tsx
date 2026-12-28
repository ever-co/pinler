// SPDX-License-Identifier: Apache-2.0
// The destinations a workspace proposes for the catalog. They stay in the workspace: nothing here sends them anywhere.
import { ForEditors } from '@ever-pinler/contract-feature/view';
import { ErrorMessage } from '@ever-pinler/kit-ui';
import { type DestinationProposal, listDestinationProposals, proposeDestination, removeDestinationProposal } from '@ever-pinler/runtime-api-client/api';
import { mutation, query, useCache } from '@ever-pinler/runtime-data';
import { For, Show } from 'solid-js';
import { catalogGuide, displayDate, monogramOf } from './labels.ts';
import { OutLink } from './parts.tsx';
import styles from './submissions.module.css';
import { text } from './texts/texts.ts';

// A proposal belongs to the workspace, so every project shows the same list.
const proposalsKey = ['submissions', 'proposals'] as const;
const addressId = 'proposal-address';

function readProposals() {
  return query(() => ({ key: proposalsKey, read: (signal) => listDestinationProposals({ signal }) }));
}

/** Puts an address into the form below and the focus on it. The person still presses the button. */
function proposeAddress(url: string) {
  const field = document.getElementById(addressId);
  if (!(field instanceof HTMLInputElement)) return;
  field.value = url;
  field.focus();
}

/** Beside a site or a list the catalog does not have: takes its address over into the form, or says that is done. */
export function ProposeCandidate(props: { kind: DestinationProposal['kind']; name: string; url: string }) {
  const proposals = readProposals();
  const isProposed = () => {
    const key = props.name.toLowerCase();
    return proposals.data()?.some((one) => one.kind === props.kind && one.key === key) ?? false;
  };
  return (
    <Show
      when={!isProposed()}
      fallback={<span class={styles.muted}>{text('proposed')}</span>}
    >
      <ForEditors>
        <button
          type="button"
          class="text-button"
          aria-label={text('proposeNamed', { name: props.name })}
          onClick={() => proposeAddress(props.url)}
        >
          {text('propose')}
        </button>
      </ForEditors>
    </Show>
  );
}

function Proposal(props: { proposal: DestinationProposal; busy: boolean; onRemove: () => void }) {
  return (
    <li class={styles.item}>
      <span class={styles.mark} aria-hidden="true">
        {monogramOf(props.proposal.key)}
      </span>
      <div class={styles.itemBody}>
        <h3>
          <OutLink href={props.proposal.url}>{props.proposal.key}</OutLink>
        </h3>
        <Show when={props.proposal.takes}>{(takes) => <p class={styles.muted}>{takes()}</p>}</Show>
        <p class={styles.muted}>
          <Show when={props.proposal.destination} fallback={text('proposedOn', { day: displayDate(props.proposal.proposedAt) })}>
            {(held) => text('proposalAdded', { name: held().name })}
          </Show>
        </p>
        <Show when={props.proposal.rulesUrl}>
          {(rules) => (
            <p>
              <OutLink href={rules()}>{text('proposalRules')}</OutLink>
            </p>
          )}
        </Show>
      </div>
      <ForEditors>
        <div class={styles.itemControls}>
          <button
            type="button"
            class="text-button"
            aria-label={text('removeProposal', { name: props.proposal.key })}
            disabled={props.busy}
            onClick={() => props.onRemove()}
          >
            {text('remove')}
          </button>
        </div>
      </ForEditors>
    </li>
  );
}

/** The form that keeps a proposal in the workspace, and every proposal so far. */
export function Proposals() {
  const cache = useCache();
  const list = readProposals();
  const show = (found: DestinationProposal[]) => cache.write(proposalsKey, found);
  const propose = mutation({
    run: (asked: { form: HTMLFormElement; url: string; takes: string; rulesUrl: string }) =>
      proposeDestination({ body: { url: asked.url, takes: asked.takes, rulesUrl: asked.rulesUrl } }),
    // What the person typed stays in the form until the proposal is kept.
    onDone: (found, asked) => {
      show(found);
      asked.form.reset();
    },
  });
  const remove = mutation({ run: (id: string) => removeDestinationProposal({ path: { id } }), onDone: show });
  const busy = () => propose.working() || remove.working();
  return (
    <section class="panel">
      <div class="panel-title">
        <h2>{text('proposeDestination')}</h2>
      </div>
      <ForEditors first={list.data()?.length === 0} missing={text('noProposals')}>
        <form
          class={styles.form}
          onSubmit={(event) => {
            event.preventDefault();
            const form = event.currentTarget;
            const fields = new FormData(form);
            const value = (name: string) => String(fields.get(name) ?? '').trim();
            propose.start({ form, url: value('url'), takes: value('takes'), rulesUrl: value('rulesUrl') });
          }}
        >
          <p class={styles.muted}>{text('proposeNote')}</p>
          <label>
            {text('proposalAddress')}
            <input
              id={addressId}
              name="url"
              type="url"
              required
              pattern="https://.*"
              maxlength={2000}
              placeholder={text('addressExample')}
            />
          </label>
          <div class="form-row">
            <label>
              {text('proposalTakes')} <span class="optional">{text('optional')}</span>
              <input name="takes" maxlength={500} />
            </label>
            <label>
              {text('proposalRulesPage')} <span class="optional">{text('optional')}</span>
              <input name="rulesUrl" type="url" pattern="https://.*" maxlength={2000} placeholder={text('addressExample')} />
            </label>
          </div>
          <div class="actions">
            <button type="submit" disabled={busy()}>
              {text('keepProposal')}
            </button>
          </div>
        </form>
      </ForEditors>
      <ErrorMessage error={list.error() ?? propose.error() ?? remove.error()} />
      <Show when={list.data()?.length}>
        <ul class={styles.items}>
          <For each={list.data()}>{(proposal) => <Proposal proposal={proposal} busy={busy()} onRemove={() => remove.start(proposal.id)} />}</For>
        </ul>
      </Show>
      <p class={styles.proposal}>
        <OutLink href={catalogGuide}>{text('proposeInCatalog')}</OutLink>
      </p>
    </section>
  );
}
