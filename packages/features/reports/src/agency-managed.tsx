// SPDX-License-Identifier: Apache-2.0
// One report of the agency: who may approve a source for it, who may read it, and what it says now.
import { createMayChange } from '@ever-pinler/contract-feature/view';
import { ErrorMessage, IssuedToken, LoadingRows } from '@ever-pinler/kit-ui';
import { readAll } from '@ever-pinler/runtime-api-client';
import {
  type AgencyReport,
  getAgencyCoverage,
  type IssuedAgencyShare,
  type IssuedAgencyToken,
  issueAgencyInvitation,
  issueAgencyShare,
  listAgencySources,
  revokeAgencyInvitation,
  revokeAgencyShare,
} from '@ever-pinler/runtime-api-client/api';
import { mutation, query, useCache } from '@ever-pinler/runtime-data';
import { displayTime } from '@ever-pinler/runtime-strings';
import { createSignal, For, Show } from 'solid-js';
import { agencyLink, linkLifetimes, reportsKey, usualLifetime } from './agency.ts';
import styles from './agency.module.css';
import { AgencySummary } from './agency-summary.tsx';
import { text } from './texts/texts.ts';

interface PartProps {
  project: string;
  report: AgencyReport;
}

/** The code a client approves with. A new one ends the one before. */
function Invitation(props: PartProps) {
  const cache = useCache();
  const path = () => ({ id: props.project, reportId: props.report.id });
  const readAgain = () => cache.invalidate(reportsKey(props.project));
  const [issued, setIssued] = createSignal<IssuedAgencyToken>();
  const create = mutation({
    run: () => issueAgencyInvitation({ path: path() }),
    onDone: async (made) => {
      setIssued(made);
      await readAgain();
    },
  });
  const stop = mutation({
    run: () => revokeAgencyInvitation({ path: path() }),
    onDone: async () => {
      setIssued(undefined);
      await readAgain();
    },
  });
  return (
    <section class={`panel ${styles.part}`} aria-labelledby="agency-invite">
      <h2 id="agency-invite" class={styles.title}>
        {text('inviteOwners')}
      </h2>
      <p class={styles.note}>{text('inviteNote')}</p>
      <div class={styles.buttons}>
        <button type="button" disabled={create.working()} onClick={() => create.start()}>
          {props.report.inviteExpiresAt ? text('replaceInvitation') : text('createInvitation')}
        </button>
        <Show when={props.report.inviteExpiresAt}>
          <button type="button" class="text-button" disabled={stop.working()} onClick={() => stop.start()}>
            {text('revokeInvitation')}
          </button>
        </Show>
      </div>
      <Show when={issued()} keyed>
        {(code) => <IssuedToken class={styles.issued} label={text('invitationCode')} value={code.token} />}
      </Show>
      <InvitationEnds report={props.report} />
      <ErrorMessage error={create.error() ?? stop.error()} />
    </section>
  );
}

/** The link a reader without an account opens. It shows the sources picked here, and a new one ends the one before. */
function SharedLink(props: PartProps) {
  const cache = useCache();
  const path = () => ({ id: props.project, reportId: props.report.id });
  const readAgain = () => cache.invalidate(reportsKey(props.project));
  const [issued, setIssued] = createSignal<IssuedAgencyShare>();
  const [picked, setPicked] = createSignal<readonly string[]>([]);
  const sources = query(() => ({
    key: ['agency-sources', props.project, props.report.id],
    read: (signal) => readAll((page) => listAgencySources({ path: path(), query: page, signal })),
  }));
  // A source that was withdrawn since is picked no more.
  const chosen = () => picked().filter((id) => sources.data()?.some((source) => source.approvalId === id));
  const create = mutation({
    run: (hours: number) => issueAgencyShare({ path: path(), body: { approvalIds: chosen(), hours } }),
    onDone: async (made) => {
      setIssued(made);
      await readAgain();
    },
  });
  const stop = mutation({
    run: () => revokeAgencyShare({ path: path() }),
    onDone: async () => {
      setIssued(undefined);
      await readAgain();
    },
  });
  const pick = (id: string, on: boolean) => setPicked(on ? [...chosen(), id] : chosen().filter((one) => one !== id));
  const submit = (event: SubmitEvent & { currentTarget: HTMLFormElement }) => {
    event.preventDefault();
    create.start(Number(new FormData(event.currentTarget).get('hours')));
  };
  return (
    <section class={`panel ${styles.part}`} aria-labelledby="agency-share">
      <div class={styles.top}>
        <h2 id="agency-share" class={styles.title}>
          {text('shareCounts')}
        </h2>
        <button type="button" class="text-button" disabled={sources.reading()} onClick={() => sources.readAgain()}>
          {text('refreshSources')}
        </button>
      </div>
      <p class={styles.note}>{text('shareNote')}</p>
      <Show when={sources.loading()}>
        <LoadingRows label={text('loadingSources')} rows={3} />
      </Show>
      <Show when={sources.data()?.length === 0}>
        <p>{text('noSources')}</p>
      </Show>
      <form class={styles.stack} onSubmit={submit}>
        <Show when={sources.data()?.length}>
          <fieldset class={styles.choices}>
            <legend>{text('approvedLegend')}</legend>
            <For each={sources.data()} keyed={(source) => source.approvalId}>
              {(source) => (
                <label class="check">
                  <input
                    type="checkbox"
                    checked={chosen().includes(source().approvalId)}
                    onChange={(event) => pick(source().approvalId, event.currentTarget.checked)}
                  />
                  {source().label}
                </label>
              )}
            </For>
          </fieldset>
        </Show>
        <div class={styles.form}>
          <label>
            {text('linkLifetime')}
            <select name="hours">
              <For each={linkLifetimes}>
                {(hours) => (
                  <option value={hours} selected={hours === usualLifetime}>
                    {text(`lifetime.${hours}`)}
                  </option>
                )}
              </For>
            </select>
          </label>
          <button type="submit" class="primary" disabled={chosen().length === 0 || create.working()}>
            {text('issueLink')}
          </button>
          <Show when={props.report.shareExpiresAt}>
            <button type="button" class="text-button" disabled={stop.working()} onClick={() => stop.start()}>
              {text('revokeLink')}
            </button>
          </Show>
        </div>
      </form>
      <Show when={issued()} keyed>
        {(link) => (
          <IssuedToken
            class={styles.issued}
            label={text('sharedLink')}
            value={agencyLink(window.location.origin, props.report.id, link.token)}
          />
        )}
      </Show>
      <LinkEnds report={props.report} />
      <ErrorMessage error={sources.error() ?? create.error() ?? stop.error()} />
    </section>
  );
}

function LinkEnds(props: { report: AgencyReport }) {
  return (
    <Show when={props.report.shareExpiresAt}>
      {(until) => <p class={styles.note}>{text('linkEnds', { time: displayTime(until()) })}</p>}
    </Show>
  );
}

function InvitationEnds(props: { report: AgencyReport }) {
  return (
    <Show when={props.report.inviteExpiresAt}>
      {(until) => <p class={styles.note}>{text('invitationEnds', { time: displayTime(until()) })}</p>}
    </Show>
  );
}

export function ManagedReport(props: PartProps & { id: string }) {
  const mayChange = createMayChange();
  return (
    <>
      <Show when={mayChange()}>
        <div class={styles.columns}>
          <Invitation project={props.project} report={props.report} />
          <SharedLink project={props.project} report={props.report} />
        </div>
      </Show>
      <section class={`panel ${styles.part}`} aria-label={text('agencyCoverage')}>
        <AgencySummary
          name={['agency-summary', props.project, props.id]}
          read={(limit, offset, signal) =>
            getAgencyCoverage({ path: { id: props.project, reportId: props.id }, query: { limit, offset }, ...(signal && { signal }) })
          }
          heading={(title) => <h2 class={styles.title}>{title ?? text('agencyCoverage')}</h2>}
        />
        {/* Whoever may hand out neither still reads that a link is out, and until when. */}
        <Show when={!mayChange()}>
          <InvitationEnds report={props.report} />
          <LinkEnds report={props.report} />
        </Show>
      </section>
    </>
  );
}
