// SPDX-License-Identifier: Apache-2.0
import type { SectionProps } from '@ever-pinler/contract-feature';
import { ForEditors } from '@ever-pinler/contract-feature/view';
import { declareRow, Empty, ErrorMessage, Icon, Link, LoadingRows, NativeSelect } from '@ever-pinler/kit-ui';
import {
  type AlertRule,
  type AlertSink,
  type AlertTrigger,
  createAlertRule,
  listAlertRules,
  listAlertSinks,
  listResearchAlerts,
  markResearchAlertRead,
  type ResearchAlert,
  retryAlertDelivery,
  setAlertRuleState,
} from '@ever-pinler/runtime-api-client/api';
import { mutation, query, useCache } from '@ever-pinler/runtime-data';
import { displayTime } from '@ever-pinler/runtime-strings';
import { createSignal, For, Show } from 'solid-js';
import styles from './alerts.module.css';
import { deliveryLabel, headlineOf, iconOf, kindLabel, kindNote, kinds, leadsOf, mayRetry, sourceOf } from './labels.ts';
import { text } from './texts/texts.ts';

/** The alerts one page shows; one more is asked for, to know whether a next page exists. */
const pageSize = 20;
/** How often the inbox is read again while the page is open. */
const refreshEvery = 10_000;
const inboxChannel = 'inbox';

type Send = () => Promise<unknown>;

/** The channel that is this page has the name of its list. The server calls it an inbox, which is where messages are. */
function channelName(sinks: readonly AlertSink[] | undefined, id: string) {
  if (id === inboxChannel) return text('inbox');
  return sinks?.find((sink) => sink.id === id)?.name ?? id;
}

function AlertEntry(props: { alert: ResearchAlert; base: string; sinks: readonly AlertSink[] | undefined; working: boolean; send: (send: Send) => void }) {
  const at = () => ({ path: { id: props.alert.projectId, alertId: props.alert.id } });
  const outside = () => props.alert.sinkId !== inboxChannel;
  const unread = () => props.alert.readAt === null;
  return (
    <li ref={(row) => declareRow(row, () => ({}))} class={styles.entry} data-unread={unread() ? '' : undefined}>
      <span class={styles.mark} aria-hidden="true">
        <Icon name={iconOf(props.alert)} />
      </span>
      <div class={styles.body}>
        <h3>{headlineOf(props.alert)}</h3>
        <p class={styles.meta}>
          <Show when={unread()}>
            <span class={styles.unread}>{text('unread')}</span>
            {' · '}
          </Show>
          {sourceOf(props.alert)} · <time datetime={props.alert.observedAt}>{displayTime(props.alert.observedAt)}</time>
          <Show when={outside()}>
            {' · '}
            {text('delivery', { channel: channelName(props.sinks, props.alert.sinkId), delivery: deliveryLabel(props.alert.delivery), attempts: props.alert.attempts })}
          </Show>
        </p>
        <Show when={props.alert.details?.length}>
          <ul class={styles.details}>
            <For each={props.alert.details}>{(line) => <li>{line}</li>}</For>
          </ul>
        </Show>
      </div>
      <div class={styles.controls}>
        <span class={styles.leads}>
          <For each={leadsOf(props.alert, props.base)}>
            {(lead) => (
              <Link class="text-link" href={lead.href}>
                {lead.label}
              </Link>
            )}
          </For>
        </span>
        <span class={styles.actions}>
          <Show when={unread()}>
            <ForEditors>
              <button type="button" class="text-button" disabled={props.working} onClick={() => props.send(() => markResearchAlertRead(at()))}>
                {text('markRead')}
              </button>
            </ForEditors>
          </Show>
          <Show when={mayRetry(props.alert)}>
            <ForEditors>
              <button type="button" class="text-button" disabled={props.working} onClick={() => props.send(() => retryAlertDelivery(at()))}>
                {text('retry')}
              </button>
            </ForEditors>
          </Show>
        </span>
      </div>
    </li>
  );
}

/** An inbox without alerts: the empty state of the kit, or a line when an earlier page had some. */
function Nothing(props: { further: boolean }) {
  return (
    <Show when={props.further} fallback={<Empty title={text('noneYet')} icon="bell" />}>
      <p class={styles.note}>{text('noFurther')}</p>
    </Show>
  );
}

function Inbox(props: { project: string; base: string; sinks: readonly AlertSink[] | undefined; working: boolean; send: (send: Send) => void }) {
  const [offset, setOffset] = createSignal(0);
  const inbox = query(() => ({
    key: ['alerts', props.project, 'inbox', offset()],
    read: (signal) => listResearchAlerts({ path: { id: props.project }, query: { limit: pageSize + 1, offset: offset() }, signal }),
    poll: refreshEvery,
    keepPrevious: true,
  }));
  const shown = () => inbox.data()?.slice(0, pageSize) ?? [];
  const hasNext = () => (inbox.data()?.length ?? 0) > pageSize;
  return (
    <section class="panel" aria-labelledby="inbox-title">
      <div class="panel-title">
        <h2 id="inbox-title">{text('inbox')}</h2>
      </div>
      <ErrorMessage error={inbox.error()} />
      <Show when={!inbox.loading()} fallback={<LoadingRows label={text('loading')} rows={4} />}>
        <Show when={shown().length > 0} fallback={<Nothing further={offset() > 0} />}>
          <ul class={[styles.entries, styles.inbox]}>
            <For each={shown()}>{(alert) => <AlertEntry alert={alert} base={props.base} sinks={props.sinks} working={props.working} send={props.send} />}</For>
          </ul>
        </Show>
      </Show>
      <Show when={offset() > 0 || hasNext()}>
        <nav class={styles.pager} aria-label={text('pages')}>
          <button type="button" class="quiet" disabled={offset() === 0} onClick={() => setOffset(Math.max(0, offset() - pageSize))}>
            {text('previous')}
          </button>
          <button type="button" class="quiet" disabled={!hasNext()} onClick={() => setOffset(offset() + pageSize)}>
            {text('next')}
          </button>
        </nav>
      </Show>
    </section>
  );
}

function RuleEntry(props: { rule: AlertRule; sinks: readonly AlertSink[] | undefined; working: boolean; send: (send: Send) => void }) {
  const toggle = () =>
    setAlertRuleState({ path: { id: props.rule.projectId, ruleId: props.rule.id }, body: { enabled: !props.rule.enabled } });
  return (
    <li class={styles.entry}>
      <span class={styles.mark} aria-hidden="true">
        <Icon name="bell" />
      </span>
      <div class={styles.body}>
        <h3>{kindLabel(props.rule.trigger)}</h3>
        <p class={styles.meta}>
          {text('ruleLine', { channel: channelName(props.sinks, props.rule.sinkId), state: props.rule.enabled ? text('enabled') : text('paused') })}
        </p>
      </div>
      <div class={styles.controls}>
        <ForEditors>
          <button type="button" class="text-button" disabled={props.working} onClick={() => props.send(toggle)}>
            {props.rule.enabled ? text('pause') : text('resume')}
          </button>
        </ForEditors>
      </div>
    </li>
  );
}

function Rules(props: {
  project: string;
  rules: readonly AlertRule[] | undefined;
  sinks: readonly AlertSink[] | undefined;
  working: boolean;
  send: (send: Send) => void;
}) {
  const [kind, setKind] = createSignal<AlertTrigger>('run-failed');
  const [channel, setChannel] = createSignal(inboxChannel);
  const existing = () => props.rules?.find((rule) => rule.trigger === kind() && rule.sinkId === channel());
  const ready = () => props.rules !== undefined && props.sinks !== undefined;
  const subscribe = (event: SubmitEvent) => {
    event.preventDefault();
    const found = existing();
    if (found) props.send(() => setAlertRuleState({ path: { id: props.project, ruleId: found.id }, body: { enabled: true } }));
    else props.send(() => createAlertRule({ path: { id: props.project }, body: { trigger: kind(), sinkId: channel() } }));
  };
  const pick = (value: string) => {
    const found = kinds.find((one) => one === value);
    if (found) setKind(found);
  };
  return (
    <section class="panel" aria-labelledby="rules-title">
      <div class="panel-title">
        <h2 id="rules-title">{text('rules')}</h2>
      </div>
      <ForEditors first={props.rules?.length === 0} missing={text('noRules')}>
        <form class={styles.form} onSubmit={subscribe}>
          <label>
            {text('condition')}
            <NativeSelect value={kind()} choices={kinds.map((one) => ({ value: one, label: kindLabel(one) }))} onPick={pick} />
          </label>
          <label>
            {text('deliverTo')}
            <NativeSelect value={channel()} choices={(props.sinks ?? []).map(({ id }) => ({ value: id, label: channelName(props.sinks, id) }))} onPick={setChannel} />
          </label>
          <button type="submit" class="primary" disabled={props.working || !ready() || existing()?.enabled === true}>
            {existing()?.enabled ? text('ruleEnabled') : text('enableRule')}
          </button>
        </form>
        <Show when={channel() !== inboxChannel}>
          <p class={styles.note}>{text('outside')}</p>
        </Show>
        <p class={styles.note}>{kindNote(kind())}</p>
      </ForEditors>
      <Show when={(props.rules?.length ?? 0) > 0}>
        <ul class={styles.entries}>
          <For each={props.rules ?? []}>{(rule) => <RuleEntry rule={rule} sinks={props.sinks} working={props.working} send={props.send} />}</For>
        </ul>
      </Show>
    </section>
  );
}

/** The alerts of a project: the inbox, newest first and read again every few seconds, and the rules that fill it. */
export default function Alerts(props: SectionProps) {
  const id = () => props.project.id;
  const cache = useCache();
  const rules = query(() => ({ key: ['alerts', id(), 'rules'], read: (signal) => listAlertRules({ path: { id: id() }, signal }) }));
  const sinks = query(() => ({ key: ['alerts', id(), 'sinks'], read: (signal) => listAlertSinks({ path: { id: id() }, signal }) }));
  const change = mutation<Send, unknown>({ run: (send) => send(), onDone: () => cache.invalidate(['alerts', id()]) });
  return (
    <div class={styles.page}>
      <ErrorMessage error={rules.error() ?? sinks.error() ?? change.error()} />
      <Inbox project={id()} base={props.base} sinks={sinks.data()} working={change.working()} send={(send) => change.start(send)} />
      <Rules project={id()} rules={rules.data()} sinks={sinks.data()} working={change.working()} send={(send) => change.start(send)} />
    </div>
  );
}
