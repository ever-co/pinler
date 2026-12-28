// SPDX-License-Identifier: Apache-2.0
// What this project shares with the reports of others. A person reads who asks and for what before the yes, says under
// which name the counts may be shown, and takes the yes back at any time.
import { createMayChange, ForEditors } from '@ever-pinler/contract-feature/view';
import { ErrorMessage, LoadingRows, WhoCanChange } from '@ever-pinler/kit-ui';
import { readAll } from '@ever-pinler/runtime-api-client';
import {
  type AgencyInvitation,
  type AgencyProjectApproval,
  approveAgencySource,
  listProjectAgencyApprovals,
  previewAgencyInvitation,
  withdrawAgencyApproval,
} from '@ever-pinler/runtime-api-client/api';
import { mutation, query, useCache } from '@ever-pinler/runtime-data';
import { createSignal, For, Show } from 'solid-js';
import styles from './agency.module.css';
import { text } from './texts/texts.ts';

const longestLabel = 80;
const approvalsKey = (project: string) => ['agency-approvals', project] as const;

function Yes(props: { project: string; token: string; invitation: AgencyInvitation; onDone: () => void }) {
  const cache = useCache();
  const [label, setLabel] = createSignal('');
  const [agreed, setAgreed] = createSignal(false);
  const approve = mutation({
    run: () =>
      approveAgencySource({
        path: { id: props.project },
        body: {
          reportId: props.invitation.id,
          token: props.token,
          dataset: props.invitation.dataset,
          label: label().trim(),
        },
      }),
    onDone: async () => {
      props.onDone();
      await cache.invalidate(approvalsKey(props.project));
    },
  });
  return (
    <form
      class={`${styles.stack} ${styles.asked}`}
      onSubmit={(event) => {
        event.preventDefault();
        approve.start();
      }}
    >
      <div>
        <h3>{props.invitation.title}</h3>
        <p class={styles.note}>{text('managingProject', { domain: props.invitation.ownerDomain })}</p>
      </div>
      <p>{text('approveNote')}</p>
      <label class={styles.pick}>
        {text('sharedLabel')}
        <input required maxlength={longestLabel} value={label()} onInput={(event) => setLabel(event.currentTarget.value)} />
      </label>
      <label class="check">
        <input type="checkbox" required checked={agreed()} onChange={(event) => setAgreed(event.currentTarget.checked)} />
        {text('approveCheck')}
      </label>
      <div>
        <button type="submit" disabled={approve.working() || !agreed() || !label().trim()}>
          {text('approve')}
        </button>
      </div>
      <ErrorMessage error={approve.error()} />
    </form>
  );
}

function Given(props: { project: string; approval: AgencyProjectApproval }) {
  const cache = useCache();
  const withdraw = mutation({
    run: () => withdrawAgencyApproval({ path: { id: props.project, approvalId: props.approval.approvalId } }),
    onDone: () => cache.invalidate(approvalsKey(props.project)),
  });
  return (
    <li class={styles.given}>
      <div>
        <h3>{props.approval.reportTitle}</h3>
        <p class={styles.note}>{text('sharedAs', { label: props.approval.label })}</p>
      </div>
      <ForEditors>
        <button type="button" class="text-button" disabled={withdraw.working()} onClick={() => withdraw.start()}>
          {text('withdraw', { label: props.approval.label })}
        </button>
      </ForEditors>
      <ErrorMessage error={withdraw.error()} />
    </li>
  );
}

function NoApprovals(props: { mayChange: boolean }) {
  return (
    <Show when={props.mayChange} fallback={<WhoCanChange role="editor" missing={text('noApprovals')} />}>
      <p class={styles.note}>{text('noApprovals')}</p>
    </Show>
  );
}

/** The code of a report of somebody else, to read what it asks for before the yes. */
function InvitationCode(props: { code: string; working: boolean; onChange: (code: string) => void; onReview: () => void }) {
  return (
    <form
      class={styles.form}
      onSubmit={(event) => {
        event.preventDefault();
        props.onReview();
      }}
    >
      <label>
        {text('sourceCode')}
        <input
          type="password"
          autocomplete="off"
          required
          value={props.code}
          onInput={(event) => props.onChange(event.currentTarget.value.trim())}
        />
      </label>
      <button type="submit" disabled={props.working}>
        {text('reviewInvitation')}
      </button>
    </form>
  );
}

export function GivenApprovals(props: { project: string }) {
  const mayChange = createMayChange();
  const [code, setCode] = createSignal('');
  const [asked, setAsked] = createSignal<{ invitation: AgencyInvitation; token: string }>();
  const approvals = query(() => ({
    key: approvalsKey(props.project),
    read: (signal) => readAll((page) => listProjectAgencyApprovals({ path: { id: props.project }, query: page, signal })),
  }));
  const preview = mutation({
    run: (token: string) => previewAgencyInvitation({ path: { id: props.project }, body: { token } }),
    onStart: () => setAsked(undefined),
    onDone: (invitation, token) => setAsked({ invitation, token }),
  });
  // Another code in the field is another question, so the answer to the one before goes.
  const shown = () => (asked()?.token === code() ? asked() : undefined);
  const done = () => {
    setCode('');
    setAsked(undefined);
  };
  return (
    <section class={`panel ${styles.part}`} aria-labelledby="agency-given">
      <h2 id="agency-given" class={styles.title}>
        {text('givenApprovals')}
      </h2>
      <Show when={mayChange()}>
        <InvitationCode code={code()} working={preview.working()} onChange={setCode} onReview={() => preview.start(code())} />
      </Show>
      <ErrorMessage error={preview.error() ?? approvals.error()} />
      <Show when={shown()} keyed>
        {(open) => <Yes project={props.project} token={open.token} invitation={open.invitation} onDone={done} />}
      </Show>
      <Show when={approvals.loading()}>
        <LoadingRows label={text('loadingApprovals')} rows={2} />
      </Show>
      <Show when={approvals.data()}>
        {(given) => (
          <Show when={given().length > 0} fallback={<NoApprovals mayChange={mayChange()} />}>
            <ul class={styles.list}>
              <For each={given()} keyed={(one) => one.approvalId}>
                {(one) => <Given project={props.project} approval={one()} />}
              </For>
            </ul>
          </Show>
        )}
      </Show>
    </section>
  );
}
