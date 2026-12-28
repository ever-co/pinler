// SPDX-License-Identifier: Apache-2.0
/** The messages of a conversation: questions, answers in the order they were written, and the steps between them. */
import { Icon, type IconName, Link } from '@ever-pinler/kit-ui';
import type { SidePanelProps } from '@ever-pinler/contract-feature';
import type { ChatMessage, ChatPart, ChatStep } from '@ever-pinler/runtime-api-client/api';
import { createSignal, For, Match, Show, Switch } from 'solid-js';
import styles from './chat.module.css';
import { beginningOf } from './long.ts';
import { isOwnTurn, type OwnTurn, threadOf } from './own.ts';
import { OwnTurnItem } from './own.tsx';
import { text } from './texts/texts.ts';

const stateIcons: Record<ChatStep['state'], IconName> = {
  running: 'loader-circle',
  done: 'chevron-right',
  failed: 'x',
  waiting: 'clock',
  skipped: 'x',
};

/** `list_projects` reads as "List projects". */
export function toolName(tool: string): string {
  const words = tool.replaceAll('_', ' ');
  return words.charAt(0).toUpperCase() + words.slice(1);
}

/** The paragraphs of a text, split at empty lines; a single line break stays one. */
export function paragraphsOf(words: string): string[] {
  return words
    .split(/\n{2,}/)
    .map((paragraph) => paragraph.trim())
    .filter((paragraph) => paragraph.length > 0);
}

function Words(props: { text: string }) {
  return <For each={paragraphsOf(props.text)}>{(paragraph) => <p class={styles.paragraph}>{paragraph}</p>}</For>;
}

/** A value of a call. A long one begins with its first words, says how much follows and opens whole. */
function CallValue(props: { value: string }) {
  const [isOpen, setOpen] = createSignal(false);
  return (
    <dd>
      <Show when={beginningOf(props.value)} fallback={props.value}>
        {(long) => (
          <>
            {isOpen() ? props.value : `${long().beginning}…`}{' '}
            <button type="button" class={styles.more} aria-expanded={isOpen() ? 'true' : 'false'} onClick={() => setOpen(!isOpen())}>
              {isOpen() ? text('lessCharacters') : text('moreCharacters', { count: long().more })}
            </button>
          </>
        )}
      </Show>
    </dd>
  );
}

/**
 * What a yes decides: why the person is asked when the step would run at once in another conversation, what it does,
 * then each value it is about under its name. A text that is approved and an address that is opened stand there whole.
 */
function Decision(props: { decision: NonNullable<ChatStep['decision']> }) {
  return (
    <>
      <Show when={props.decision.because}>
        {(because) => <p class={styles.note}>{text(`because.${because()}`)}</p>}
      </Show>
      <p class={styles.paragraph}>{props.decision.words}</p>
      <Show when={props.decision.shows.length > 0}>
        <dl class={styles.decided}>
          <For each={props.decision.shows}>
            {(shown) => (
              <div>
                <dt>{shown.label}</dt>
                <For each={shown.values}>
                  {(value) => (props.decision.because === 'outside_text' ? <CallValue value={value} /> : <dd>{value}</dd>)}
                </For>
              </div>
            )}
          </For>
        </dl>
      </Show>
    </>
  );
}

function Step(props: {
  step: ChatStep;
  canDecide: boolean;
  onDecide: (step: string, run: boolean) => void;
  onFollow: () => void;
}) {
  return (
    <li class={styles.step} data-state={props.step.state}>
      <div class={styles.stepLine}>
        <Icon name={stateIcons[props.step.state]} class={styles.stepIcon} />
        <span class={styles.stepTool}>{toolName(props.step.tool)}</span>
        <span class={styles.stepState}>{text(`step.${props.step.state}`)}</span>
      </div>
      <Show when={props.step.state === 'waiting'}>
        <div class={styles.decision}>
          <Show when={props.step.decision} fallback={<p class={styles.paragraph}>{text('mayCost')}</p>}>
            {(decision) => <Decision decision={decision()} />}
          </Show>
          <Show when={props.step.price}>{(price) => <strong class={styles.price}>{price()}</strong>}</Show>
          <div class={styles.decisionActions}>
            <button
              type="button"
              class="primary"
              disabled={!props.canDecide}
              onClick={() => props.onDecide(props.step.id, true)}
            >
              {text(props.step.decision ? 'agree' : 'run')}
            </button>
            <button
              type="button"
              class="quiet"
              disabled={!props.canDecide}
              onClick={() => props.onDecide(props.step.id, false)}
            >
              {text(props.step.decision ? 'refuse' : 'skip')}
            </button>
          </div>
        </div>
      </Show>
      <Show when={props.step.links?.length}>
        <ul class={styles.links}>
          <For each={props.step.links}>
            {(link) => (
              <li>
                <Link href={link.href} class={styles.card} onClick={() => props.onFollow()}>
                  {link.label}
                  <Icon name="arrow-up-right" />
                </Link>
              </li>
            )}
          </For>
        </ul>
      </Show>
      <Show when={props.step.state === 'failed' && props.step.result}>
        {(result) => <p class={styles.failure}>{result()}</p>}
      </Show>
    </li>
  );
}

/** The parts of an answer: runs of steps are one list between the texts. */
function groups(parts: readonly ChatPart[]): Array<{ words: string } | { steps: ChatStep[] }> {
  const grouped: Array<{ words: string } | { steps: ChatStep[] }> = [];
  for (const part of parts) {
    const last = grouped.at(-1);
    if (part.kind === 'text') {
      grouped.push({ words: part.text });
      continue;
    }
    if (last && 'steps' in last) last.steps.push(part);
    else grouped.push({ steps: [part] });
  }
  return grouped;
}

function Answer(props: {
  message: ChatMessage;
  isLast: boolean;
  sending: boolean;
  onDecide: (step: string, run: boolean) => void;
  onFollow: () => void;
}) {
  return (
    <>
      <For each={groups(props.message.parts)}>
        {(group) => (
          <Show
            when={'steps' in group && (group as { steps: ChatStep[] }).steps}
            fallback={<Words text={(group as { words: string }).words} />}
          >
            {(steps) => (
              <ol class={styles.steps} aria-label={text('steps')}>
                <For each={steps()}>
                  {(step) => (
                    <Step
                      step={step}
                      canDecide={props.isLast && !props.sending}
                      onDecide={props.onDecide}
                      onFollow={props.onFollow}
                    />
                  )}
                </For>
              </ol>
            )}
          </Show>
        )}
      </For>
      <Switch>
        <Match when={props.message.state === 'writing'}>
          <p class={styles.writing} role="status">
            <Icon name="loader-circle" class={styles.spin} />
            {text('writing')}
          </p>
        </Match>
        <Match when={props.message.state === 'stopped'}>
          <p class={styles.note}>{text('stopped')}</p>
        </Match>
        <Match when={props.message.failure}>{(failure) => <p class={styles.failure}>{failure()}</p>}</Match>
      </Switch>
    </>
  );
}

interface MessagesProps {
  messages: readonly ChatMessage[];
  /** The questions Pinler answered itself, which stand between the messages. */
  own: readonly OwnTurn[];
  project: SidePanelProps['project'];
  sending: boolean;
  onDecide: (step: string, run: boolean) => void;
  onFollow: () => void;
}

export function Messages(props: MessagesProps) {
  const isLast = (message: ChatMessage) => props.messages.at(-1)?.id === message.id;
  return (
    <ol class={styles.messages} aria-label={text('conversation')}>
      <For each={threadOf(props.messages, props.own)}>
        {(item) => {
          if (isOwnTurn(item)) return <OwnTurnItem turn={item} project={props.project} onFollow={props.onFollow} />;
          return (
            <li class={styles.message} data-author={item.author}>
              <span class={styles.author}>{item.author === 'person' ? text('you') : text('pinler')}</span>
              <Show
                when={item.author === 'assistant'}
                fallback={
                  <>
                    <Show when={item.context?.title}>
                      {(title) => <span class={styles.context}>{text('askedOn', { title: title() })}</span>}
                    </Show>
                    <Words text={item.text} />
                  </>
                }
              >
                <Answer
                  message={item}
                  isLast={isLast(item)}
                  sending={props.sending}
                  onDecide={props.onDecide}
                  onFollow={props.onFollow}
                />
              </Show>
            </li>
          );
        }}
      </For>
    </ol>
  );
}
