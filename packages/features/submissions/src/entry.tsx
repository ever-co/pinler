// SPDX-License-Identifier: Apache-2.0
import type { SectionProps } from '@ever-pinler/contract-feature';
import { createMayChange, ForEditors } from '@ever-pinler/contract-feature/view';
import { ErrorMessage, Link } from '@ever-pinler/kit-ui';
import {
  approveSubmission,
  checkSubmission,
  getSubmission,
  getSubmissionHandoff,
  listSubmissionReplacements,
  recordSubmissionResult,
  refreshSubmission,
  skipSubmission,
  type SubmissionDetail,
  updateSubmissionDraft,
  withdrawSubmission,
} from '@ever-pinler/runtime-api-client/api';
import { mutation, query, useCache } from '@ever-pinler/runtime-data';
import { displayTime } from '@ever-pinler/runtime-strings';
import { useParams } from '@solidjs/router';
import type { JSX } from '@solidjs/web';
import { createSignal, For, Show, untrack } from 'solid-js';
import { DestinationRow, prepareEntry } from './destinations.tsx';
import { FormFiller } from './form-filler.tsx';
import { FormDescription, FormTexts } from './form-texts.tsx';
import { SendFromAccount } from './github.tsx';
import {
  addressLabel,
  awaitsListingPage,
  canWriteSummary,
  checkableStates,
  checklistTitle,
  displayDate,
  editableStates,
  fileLocation,
  followsThread,
  indexNote,
  latestCheck,
  latestIndexing,
  latestLink,
  latestSearch,
  linkNote,
  pinlerSends,
  type Receipt,
  receiptLabel,
  registryOf,
  replaceableStates,
  rewriteLabels,
  rewritePlaceholder,
  rulesLink,
  searchNote,
  sentAt,
  takesSubmissions,
  withdrawableStates,
} from './labels.ts';
import { EntryState, keyOf, OutLink, Picked, readProfile, Sentence } from './parts.tsx';
import { LinkBack } from './link-back.tsx';
import { PlanChoice } from './plan-choice.tsx';
import { allProjectsKey } from './projects.ts';
import styles from './submissions.module.css';
import { Terms } from './terms.tsx';
import { text } from './texts/texts.ts';
import { WriteSummary } from './writer.tsx';

type Entry = SubmissionDetail;

interface EntryProps {
  project: string;
  item: Entry;
  /** Reads again what the change of this entry moved: the entry, the lists and the counts. */
  onChanged: () => Promise<void>;
}

const handoffTool = 'get_submission_handoff';

// A line of the list as a change shows it: kept lines and the added one, marked as a diff marks them.
const kept = ' ';
const added = '+';
const diffLine = (mark: string, words: string) => `${mark} ${words}\n`;

/** A sentence that names the agent tool, with the tool written as code. */
function WithTool(props: { words: (tool: string) => string }) {
  return (
    <Sentence words={props.words}>
      <code>{handoffTool}</code>
    </Sentence>
  );
}

// What the destination's own search showed when the entry was last prepared.
function SearchLine(props: { item: Entry }) {
  const search = () => latestSearch(props.item.events);
  const note = () => {
    const found = search();
    if (!found) return null;
    return searchNote(found.state, props.item.destination?.name ?? text('theDestination'));
  };
  return (
    <Show when={search()}>
      {(found) => (
        <p class={styles.muted}>
          {note()}
          {note() ? ' ' : ''}
          <OutLink href={found().url}>{text('openSearch')}</OutLink>
        </p>
      )}
    </Show>
  );
}

function Check(props: { line: string }) {
  return (
    <Show when={rulesLink(props.line)} fallback={<li>{props.line}</li>}>
      {(rules) => (
        <li>
          <OutLink href={rules()}>{text('readRules')}</OutLink>
        </li>
      )}
    </Show>
  );
}

/** The entry's own text, written over the one Pinler made, or given back to it. */
function Rewrite(props: {
  project: string;
  item: Entry;
  placeholder: string;
  working: boolean;
  onSave: (entry: string | null) => void;
}) {
  const labels = () => rewriteLabels(props.item.change);
  // What the person typed stays while the entry is read again after another change; only giving it back clears it.
  const [draft, setDraft] = createSignal(untrack(() => props.item.entryOverride ?? ''));
  return (
    <details class={styles.rewrite}>
      <summary>{labels().title}</summary>
      <form
        onSubmit={(event) => {
          event.preventDefault();
          const entry = draft().trim();
          props.onSave(entry || null);
        }}
      >
        <textarea
          name="entry"
          rows={3}
          maxlength={1000}
          value={draft()}
          onInput={(event) => setDraft(event.currentTarget.value)}
          placeholder={props.placeholder}
          aria-label={labels().title}
        />
        <div class={`actions ${styles.actions}`}>
          <button type="submit" disabled={props.working}>
            {labels().save}
          </button>
          <Show when={props.item.entryOverride}>
            <button
              type="button"
              class="text-button"
              disabled={props.working}
              onClick={() => {
                setDraft('');
                props.onSave(null);
              }}
            >
              {labels().reset}
            </button>
          </Show>
        </div>
      </form>
      <Show when={canWriteSummary(props.item.destination)}>
        <WriteSummary project={props.project} item={props.item} onWritten={setDraft} />
      </Show>
    </details>
  );
}

function RecordAddress(props: { project: string; item: Entry; label: string; onChanged: () => Promise<void> }) {
  const record = mutation({
    run: (url: string) =>
      recordSubmissionResult({ path: { id: props.project, submissionId: props.item.id }, body: { url, route: 'manual' } }),
    onDone: () => props.onChanged(),
  });
  return (
    <>
      <form
        class={styles.record}
        onSubmit={(event) => {
          event.preventDefault();
          const url = String(new FormData(event.currentTarget).get('url') ?? '').trim();
          if (url) record.start(url);
        }}
      >
        <label>
          {props.label}
          <input name="url" type="url" pattern="https://.*" required maxlength={500} placeholder={text('addressExample')} />
        </label>
        <button type="submit" disabled={record.working()}>
          {text('recordIt')}
        </button>
      </form>
      <ErrorMessage error={record.error()} />
    </>
  );
}

/** How an approved entry goes out: a person sends every form, and an agent sends with the logins on the person's machine. */
function Send(props: EntryProps) {
  const ready = () => props.item.state === 'approved';
  const uncertain = () => props.item.state === 'uncertain';
  const mayChange = createMayChange();
  const handoff = query(() => ({
    key: keyOf(props.project, 'handoff', props.item.id, props.item.contentHash),
    read: (signal) => getSubmissionHandoff({ path: { id: props.project, submissionId: props.item.id }, signal }),
    when: ready() && mayChange(),
  }));
  const method = () => props.item.destination?.method ?? 'none';
  const byForm = () => method() === 'web-form' || method() === 'agent-api';
  const byRegistry = () => method() === 'registry-api';
  const byGitHub = () => !byForm() && !byRegistry();
  // The last step is the agent's call that records the address. The person records it with the form below.
  const publishSteps = () => handoff.data()?.steps.slice(0, -1) ?? [];
  return (
    <Show
      when={props.item.state !== 'sending'}
      fallback={
        <p class={styles.sent} role="status">
          {text('sendingNow')}
        </p>
      }
    >
      <Show when={mayChange() && (ready() || uncertain())}>
        <div class={styles.send}>
          <h3>{text('sendIt')}</h3>
          <Show when={pinlerSends(props.item)}>
            <SendFromAccount project={props.project} item={props.item} onChanged={props.onChanged} />
          </Show>
          <Show when={uncertain()}>
            <p class={styles.muted}>{text('uncertainNote')}</p>
          </Show>
          <ErrorMessage error={handoff.error()} />
          <Show when={ready() && byForm()}>
            <p class={styles.muted}>{text('byForm')}</p>
          </Show>
          <Show when={ready() && method() === 'web-form'}>
            <FormFiller project={props.project} item={props.item} />
          </Show>
          <Show when={ready() && byRegistry()}>
            <p class={styles.muted}>
              <WithTool words={(tool) => text('byRegistry', { tool })} />
            </p>
            <Show when={publishSteps().length > 0}>
              <details>
                <summary>{text('publishYourself')}</summary>
                <ol class={styles.checklist}>
                  <For each={publishSteps()}>{(step) => <li>{step}</li>}</For>
                </ol>
              </details>
            </Show>
          </Show>
          <Show when={ready() && byGitHub()}>
            <p class={styles.muted}>
              <WithTool words={(tool) => text('byGitHub', { tool })} />
            </p>
          </Show>
          <Show when={!byForm() && handoff.data()?.manualLink}>
            {(link) => (
              <p>
                <OutLink href={link()}>{text('sendYourself')}</OutLink>
              </p>
            )}
          </Show>
          <RecordAddress project={props.project} item={props.item} label={addressLabel(method())} onChanged={props.onChanged} />
        </div>
      </Show>
    </Show>
  );
}

function NeedsYou(props: { item: Entry; link: JSX.Element }) {
  const latest = () => latestCheck(props.item.events);
  return (
    <Show
      when={latest()?.reason !== 'changes-requested'}
      fallback={<Sentence words={(link) => text('changesAsked', { link })}>{props.link}</Sentence>}
    >
      <Sentence words={(link) => text('maintainerWrote', { link })}>{props.link}</Sentence>{' '}
      <Show when={latest()?.url}>
        {(answer) => (
          <>
            <OutLink href={answer()}>{text('readComment')}</OutLink>.{' '}
          </>
        )}
      </Show>
      {text('answerThere')}
    </Show>
  );
}

// What Pinler keeps watching once the entry is out.
function followUp(receipt: Receipt, registry: boolean) {
  if (receipt.kind === 'form') return text('followForm');
  if (registry) return text('followRegistry');
  if (receipt.kind === 'listing') return text('followListing');
  if (followsThread(receipt)) return text('followThread');
  return null;
}

function FollowedStatus(props: { item: Entry; receipt: Receipt; link: JSX.Element }) {
  const registry = () => registryOf(props.item.change) !== null;
  const sentence = (): ((link: string) => string) | null => {
    const state = props.item.state;
    if (state === 'accepted') return (link) => text('followAccepted', { link });
    if (state === 'declined') return (link) => text('followDeclined', { link });
    if (state === 'listed' && registry()) return (link) => text('followListedRegistry', { link });
    if (state === 'listed') return (link) => text('followListed', { link });
    if (state === 'removed' && registry()) return (link) => text('followRemovedRegistry', { link });
    if (state === 'removed') return (link) => text('followRemoved', { link });
    return null;
  };
  const sent = () => {
    const words = (link: string) => text('followSent', { day: displayDate(sentAt(props.item)), link });
    const more = props.item.state === 'sent' ? followUp(props.receipt, registry()) : null;
    if (!more) return words;
    return (link: string) => `${words(link)} ${more}`;
  };
  return (
    <Show when={props.item.state !== 'needs_you'} fallback={<NeedsYou item={props.item} link={props.link} />}>
      <Sentence words={sentence() ?? sent()}>{props.link}</Sentence>
    </Show>
  );
}

function Followed(props: EntryProps & { receipt: Receipt }) {
  const check = mutation({
    run: () => checkSubmission({ path: { id: props.project, submissionId: props.item.id } }),
    onDone: () => props.onChanged(),
  });
  const link = () => <OutLink href={props.receipt.url}>{receiptLabel(props.receipt, props.item.change)}</OutLink>;
  const listed = () => props.item.state === 'listed';
  const checkable = () => checkableStates(props.receipt).includes(props.item.state);
  const recorded = () => latestLink(props.item.events);
  const notIndexed = () => indexNote(latestIndexing(props.item.events));
  return (
    <div class={styles.followed}>
      <p class={styles.sent}>
        <FollowedStatus item={props.item} receipt={props.receipt} link={link()} />
      </p>
      <Show when={listed() && recorded()}>{(found) => <p class={styles.sent}>{linkNote(found().link)}</p>}</Show>
      <Show when={listed() && notIndexed()}>{(note) => <p class={styles.sent}>{note()}</p>}</Show>
      <Show when={props.item.error}>{(error) => <p class={styles.muted}>{error()}</p>}</Show>
      <Show when={checkable()}>
        <div class={`actions ${styles.actions}`}>
          <ForEditors>
            <button type="button" disabled={check.working()} onClick={() => check.start()}>
              {text('checkNow')}
            </button>
          </ForEditors>
          <Show when={props.item.lastCheckedAt}>
            {(when) => <span class={styles.muted}>{text('lastChecked', { when: displayTime(when()) })}</span>}
          </Show>
        </div>
      </Show>
      <ErrorMessage error={check.error()} />
      <Show when={awaitsListingPage(props.item)}>
        <ForEditors>
          <RecordAddress
            project={props.project}
            item={props.item}
            label={text('listingPageAddress')}
            onChanged={props.onChanged}
          />
        </ForEditors>
      </Show>
    </div>
  );
}

function Replacements(props: { project: string; base: string; item: Entry }) {
  const list = query(() => ({
    key: keyOf(props.project, 'replacements', props.item.id),
    read: (signal) => listSubmissionReplacements({ path: { id: props.project, submissionId: props.item.id }, signal }),
  }));
  const prepare = prepareEntry(
    () => props.project,
    () => props.base,
  );
  return (
    <div class={styles.replacements}>
      <h3>{text('tryInstead')}</h3>
      <ErrorMessage error={list.error() ?? prepare.error()} />
      <Show when={list.loading()}>
        <p role="status">{text('findingOthers')}</p>
      </Show>
      <Show when={list.data()?.length === 0}>
        <p class={styles.muted}>{text('noOther')}</p>
      </Show>
      <For each={list.data()}>{(item) => <DestinationRow item={item} base={props.base} prepare={prepare} small />}</For>
    </div>
  );
}

type Action =
  | { action: 'refresh' | 'withdraw' | 'skip' }
  | { approve: string }
  | { section?: string | null; entry?: string | null; description?: string | null };

function runAction(project: string, submissionId: string, input: Action) {
  const path = { id: project, submissionId };
  if ('approve' in input) return approveSubmission({ path, body: { contentHash: input.approve } });
  if (!('action' in input)) return updateSubmissionDraft({ path, body: input });
  if (input.action === 'refresh') return refreshSubmission({ path });
  if (input.action === 'skip') return skipSubmission({ path });
  return withdrawSubmission({ path });
}

/** The prepared entry: what it says, what is still wrong, how it goes out and what became of it. */
function Draft(props: EntryProps & { base: string }) {
  const mayChange = createMayChange();
  const profile = readProfile(() => props.project);
  const change = mutation({
    run: (input: Action) => runAction(props.project, props.item.id, input),
    onDone: () => props.onChanged(),
  });
  const prepared = () => props.item.change;
  const editable = () => editableStates.includes(props.item.state);
  const readyDraft = () => props.item.state === 'draft' && props.item.problems.length === 0;
  const sendable = () => takesSubmissions(props.item);
  const approvable = () => readyDraft() && sendable();
  const unsendable = () => readyDraft() && !sendable();
  const withdrawable = () => withdrawableStates.includes(props.item.state) && !props.item.receipt;
  const refreshLabel = () => (registryOf(prepared()) ? text('checkRegistryAgain') : text('checkListAgain'));
  const formAddress = () => prepared().form?.url;
  const formFields = () => prepared().form?.fields ?? [];
  const placeholder = () => rewritePlaceholder(prepared(), profile.data()?.summary ?? '');
  return (
    <div class={styles.draft}>
      <ErrorMessage error={change.error()} />
      <Show when={props.item.error && !props.item.receipt ? props.item.error : undefined}>
        {(error) => (
          <p class="notice" role="status">
            {error()}
          </p>
        )}
      </Show>
      <Show when={props.item.problems.length > 0}>
        <div class="notice error" role="alert">
          <ul class={styles.problems}>
            <For each={props.item.problems}>{(problem) => <li>{problem.message}</li>}</For>
          </ul>
        </div>
      </Show>
      <Show when={editable()}>
        <SearchLine item={props.item} />
      </Show>
      <Show when={editable() && props.item.sections.length > 0}>
        <Show when={mayChange()} fallback={<Picked label={text('sectionOfList')} value={props.item.section} />}>
          <label class={styles.section}>
            {text('sectionOfList')}
            <select
              value={props.item.section ?? ''}
              disabled={change.working()}
              onChange={(event) => change.start({ section: event.currentTarget.value || null })}
            >
              <option value="">{text('chooseSection')}</option>
              <For each={props.item.sections}>{(section) => <option value={section}>{section}</option>}</For>
            </select>
          </label>
        </Show>
      </Show>
      <Show when={prepared().file}>
        <div>
          <p class={styles.muted}>{fileLocation(prepared())}</p>
          <Show when={prepared().entry && !registryOf(prepared()) ? prepared().entry : undefined}>
            {(entry) => (
              <pre class={styles.diff}>
                <Show when={prepared().before}>{(before) => <span>{diffLine(kept, before())}</span>}</Show>
                <ins>{diffLine(added, entry())}</ins>
                <Show when={prepared().after}>{(after) => <span>{diffLine(kept, after()).trimEnd()}</span>}</Show>
              </pre>
            )}
          </Show>
          <Show when={prepared().content}>{(content) => <pre>{content()}</pre>}</Show>
        </div>
      </Show>
      <Show when={editable()}>
        <ForEditors>
          <Rewrite
            project={props.project}
            item={props.item}
            placeholder={placeholder()}
            working={change.working()}
            onSave={(entry) => change.start({ entry })}
          />
        </ForEditors>
      </Show>
      <Show when={editable() && formAddress()}>
        <ForEditors>
          <FormDescription
            written={props.item.descriptionOverride}
            placeholder={profile.data()?.description ?? ''}
            working={change.working()}
            onSave={(description) => change.start({ description })}
          />
        </ForEditors>
      </Show>
      <Show when={prepared().pullRequest}>
        {(pull) => (
          <div>
            <h4>{text('pullRequest')}</h4>
            <p>
              <strong>{pull().title}</strong>
            </p>
            <p class={styles.body}>{pull().body}</p>
          </div>
        )}
      </Show>
      <Show when={prepared().issue}>
        {(issue) => (
          <div>
            <h4>{text('issueOn', { repository: issue().repository ?? '' })}</h4>
            <p>
              <strong>{issue().title}</strong>
            </p>
            <p class={styles.body}>{issue().body}</p>
          </div>
        )}
      </Show>
      <Show when={formAddress() && formFields().length === 0 && prepared().summary ? prepared().summary : undefined}>
        {(summary) => (
          <div>
            <h4>{text('summaryForForm')}</h4>
            <p class={styles.body}>{summary()}</p>
          </div>
        )}
      </Show>
      <Show when={formFields().length === 0 && prepared().description ? prepared().description : undefined}>
        {(description) => (
          <div>
            <h4>{text('descriptionForForm')}</h4>
            <p class={styles.body}>{description()}</p>
          </div>
        )}
      </Show>
      <Show when={formFields().length > 0}>
        <FormTexts fields={formFields()} />
      </Show>
      <Show when={formAddress()}>
        {(address) => (
          <p>
            <OutLink href={address()}>{text('openForm')}</OutLink>
          </p>
        )}
      </Show>
      <Show when={props.item.receipt ? undefined : props.item.destination}>{(destination) => <Terms destination={destination()} />}</Show>
      <Show when={props.item.destination}>
        {(destination) => <PlanChoice project={props.project} item={props.item} destination={destination()} onChanged={props.onChanged} />}
      </Show>
      <Show when={props.item.destination}>
        {(destination) => <LinkBack project={props.project} item={props.item} destination={destination()} onChanged={props.onChanged} />}
      </Show>
      <Show when={(prepared().checklist?.length ?? 0) > 0}>
        <div>
          <h4>{checklistTitle(props.item.state)}</h4>
          <ul class={styles.checklist}>
            <For each={prepared().checklist}>{(line) => <Check line={line} />}</For>
          </ul>
        </div>
      </Show>
      <Show when={props.item.receipt} fallback={<Send project={props.project} item={props.item} onChanged={props.onChanged} />}>
        {(receipt) => <Followed project={props.project} item={props.item} receipt={receipt()} onChanged={props.onChanged} />}
      </Show>
      <Show when={replaceableStates.includes(props.item.state)}>
        <Replacements project={props.project} base={props.base} item={props.item} />
      </Show>
      <ForEditors>
        <Show when={approvable()}>
          <p class={styles.muted}>{text('approveNote')}</p>
        </Show>
      </ForEditors>
      <Show when={unsendable()}>
        <p class={styles.muted}>{text('cannotSend', { destination: props.item.destination?.name ?? text('thisDestination') })}</p>
      </Show>
      <ForEditors>
        <Show when={editable() || withdrawable()}>
          <div class={`actions ${styles.actions}`}>
            <Show when={approvable()}>
              <button
                type="button"
                class="primary"
                disabled={change.working()}
                onClick={() => change.start({ approve: props.item.contentHash })}
              >
                {text('approve')}
              </button>
            </Show>
            <Show when={editable()}>
              <button type="button" disabled={change.working()} onClick={() => change.start({ action: 'refresh' })}>
                {refreshLabel()}
              </button>
            </Show>
            <Show when={props.item.state === 'draft'}>
              <button
                type="button"
                class="text-button"
                disabled={change.working()}
                onClick={() => change.start({ action: 'skip' })}
              >
                {text('skip')}
              </button>
            </Show>
            <Show when={withdrawable()}>
              <button
                type="button"
                class="text-button"
                disabled={change.working()}
                onClick={() => change.start({ action: 'withdraw' })}
              >
                {text('withdraw')}
              </button>
            </Show>
          </div>
        </Show>
      </ForEditors>
    </div>
  );
}

/** One entry of the project, from its draft to its listing. */
export default function EntryScreen(props: SectionProps) {
  const params = useParams<{ entry: string }>();
  const cache = useCache();
  const project = () => props.project.id;
  let wasSending = false;
  const entry = query(() => ({
    key: keyOf(project(), 'entry', params.entry),
    read: async (signal) => {
      const found = await getSubmission({ path: { id: project(), submissionId: params.entry ?? '' }, signal });
      // The send ended while the page looked: the lists and counts moved with it.
      if (wasSending && found.state !== 'sending') {
        void cache.invalidate(keyOf(project(), 'entries'));
        void cache.invalidate(allProjectsKey);
      }
      wasSending = found.state === 'sending';
      return found;
    },
    poll: (data) => (data?.state === 'sending' ? 3000 : false),
  }));
  const changed = async () => {
    await Promise.all([cache.invalidate(keyOf(project())), cache.invalidate(allProjectsKey)]);
  };
  return (
    <div class={styles.page}>
      <section class="panel">
        <div class={styles.heading}>
          <Link class={styles.back} href={`${props.base}/submissions`}>
            {text('backToSubmissions')}
          </Link>
          <Show when={entry.data()}>
            {(item) => (
              <div class={styles.row}>
                <h2>{text('entryOf', { destination: item().destination?.name ?? item().destinationId })}</h2>
                <EntryState state={item().state} />
              </div>
            )}
          </Show>
        </div>
        <ErrorMessage error={entry.error()} />
        <Show when={entry.loading()}>
          <p role="status">{text('loadingEntry')}</p>
        </Show>
        <Show when={entry.data()}>
          {(item) => <Draft project={project()} base={props.base} item={item()} onChanged={changed} />}
        </Show>
      </section>
    </div>
  );
}
