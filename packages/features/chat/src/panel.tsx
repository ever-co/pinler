// SPDX-License-Identifier: Apache-2.0
/**
 * The chat beside the work: a column next to the sidebar or on the far side, the whole page, or closed to its launcher.
 * A person asks in plain words and Pinler does the work with the tools they may use; a step that may cost money waits
 * in the conversation for their yes. Narrower than two columns, the open chat takes the screen.
 */
import { allows, type OwnQuestion, type PanelPlace, type Placed, type SidePanelProps } from '@ever-pinler/contract-feature';
import { useFrame } from '@ever-pinler/contract-feature/view';
import { Icon, type IconName, Link, Menu, type MenuEntry } from '@ever-pinler/kit-ui';
import {
  type ChatContext,
  type ChatPanel as KeptPanel,
  type ChatSetup,
  getChatPanel,
  getChatSetup,
  keepChatPanel,
} from '@ever-pinler/runtime-api-client/api';
import { pendingRequest, takeRequestFor } from '@ever-pinler/runtime-start-request';
import { keepSidePanel, readSidePanel, type SidePanelChoice } from '@ever-pinler/runtime-web-client';
import { createEffect, createSignal, For, onSettled, Show } from 'solid-js';
import { ASK_EVENT, type Asked } from './ask.ts';
import styles from './chat.module.css';
import { canRetry, isWriting } from './conversation.ts';
import { Edge } from './edge.tsx';
import { Messages } from './messages.tsx';
import { type OwnTurn, withTurn } from './own.ts';
import { OwnQuestions, wordsOf } from './own.tsx';
import { clampWidth, isPlace, toggled } from './place.ts';
import { createConversation } from './state.ts';
import { text } from './texts/texts.ts';

/** The id of the panel, for the `aria-controls` of its launcher. */
export const PANEL_ID = 'ever-si-panel';

const ideas = ['idea.clicks', 'idea.engines', 'idea.keywords', 'idea.directories'] as const;

const placeButtons: ReadonlyArray<{ place: PanelPlace; icon: IconName; label: 'placeLeft' | 'placeRight' }> = [
  { place: 'left', icon: 'panel-left', label: 'placeLeft' },
  { place: 'right', icon: 'panel-right', label: 'placeRight' },
];

export default function ChatPanel(props: SidePanelProps) {
  const conversation = createConversation(() => props.project?.id);
  const [setup, setSetup] = createSignal<ChatSetup>();
  const [draft, setDraft] = createSignal('');
  const [context, setContext] = createSignal<ChatContext>();
  const frame = useFrame();
  const [own, setOwn] = createSignal<readonly OwnTurn[]>([]);
  const kept = readSidePanel();
  const keptPlace = isPlace(kept.place) ? kept.place : undefined;
  const [width, setWidth] = createSignal(clampWidth(kept.width));
  const [lastOpen, setLastOpen] = createSignal<PanelPlace | undefined>(keptPlace);
  const [lastDocked, setLastDocked] = createSignal<PanelPlace>(keptPlace === 'left' ? 'left' : 'right');
  let field: HTMLTextAreaElement | undefined;
  let log: HTMLDivElement | undefined;

  // The frame keeps the place in this browser; the chat keeps it with the account too, for the next browser.
  let placeOfAccount = keptPlace;

  function keepWithAccount(choice: SidePanelChoice) {
    if (choice.place) placeOfAccount = choice.place;
    keepChatPanel({ body: choice }).catch(() => undefined);
  }

  function remember(next: PanelPlace) {
    if (next !== 'closed') setLastOpen(next);
    if (next === 'left' || next === 'right') setLastDocked(next);
  }

  function place(next: PanelPlace) {
    remember(next);
    keepWithAccount({ place: next });
    props.onPlace(next);
    if (next !== 'closed') requestAnimationFrame(() => field?.focus());
  }

  function resize(next: number) {
    const kept = clampWidth(next, window.innerWidth);
    setWidth(kept);
    keepSidePanel({ width: kept });
    keepWithAccount({ width: kept });
  }

  /** A browser that keeps no choice yet takes the one of the account, and keeps it from then on. */
  function adopt(account: KeptPanel) {
    if (kept.width === undefined && account.width !== undefined && account.width !== width()) {
      setWidth(clampWidth(account.width));
      keepSidePanel({ width: account.width });
    }
    if (keptPlace === undefined && isPlace(account.place) && account.place !== props.place) {
      remember(account.place);
      placeOfAccount = account.place;
      props.onPlace(account.place);
    }
  }

  // The launcher of the frame opens the chat too: the account learns where. Closing is kept only from the chat itself,
  // as the frame also closes it on pages without a project.
  createEffect(
    () => props.place,
    (next) => {
      if (next === 'closed' || next === placeOfAccount) return;
      remember(next);
      keepWithAccount({ place: next });
    },
    { defer: true },
  );

  // A closed panel asks the server nothing more: pages stay as light as before until a person opens it.
  let isLoaded = false;
  function loadOnce() {
    if (isLoaded) return;
    isLoaded = true;
    void conversation.readEarlier();
    getChatSetup()
      .then((loaded) => {
        setSetup(loaded);
        takeStartRequest(loaded);
      })
      .catch(() => {
        setSetup(undefined);
        takeStartRequest(undefined);
      });
  }
  createEffect(
    () => props.place,
    (next) => {
      if (next !== 'closed') loadOnce();
    },
  );

  function send(question: string) {
    conversation.ask(question, context());
    setDraft('');
    setContext(undefined);
    requestAnimationFrame(() => log?.lastElementChild?.scrollIntoView({ block: 'end' }));
  }

  /** What Pinler answers itself, for the person who looks. */
  const ownQuestions = () => frame.features().ownQuestions.filter(({ entry }) => allows(entry.when, frame.viewer()));

  /** Puts a question Pinler answers itself after what was said so far. No model hears of it. */
  function askOwn(question: Placed<OwnQuestion>, request?: string) {
    const id = `own-${crypto.randomUUID()}`;
    const after = conversation.messages().at(-1)?.id;
    setOwn(withTurn(own(), { id, question, words: request ?? wordsOf(question), request, after }));
    requestAnimationFrame(() => {
      const turn = document.getElementById(id);
      turn?.focus({ preventScroll: true });
      turn?.scrollIntoView({ block: 'start' });
    });
  }

  function onKey(event: KeyboardEvent) {
    const shortcut = (event.ctrlKey || event.metaKey) && event.key === '/';
    if (shortcut) {
      event.preventDefault();
      place(toggled(props.place, lastOpen()));
      return;
    }
    if (event.key === 'Escape' && props.place === 'full') place(lastDocked());
  }

  /**
   * What was typed on the start page opens the conversation of the project made for it. A model is asked at once. Without
   * one Pinler answers itself where to start, and the field keeps the request when nothing of the build does. Anyone can
   * send a link, so what came into a workspace that was there before always waits in the field.
   */
  function takeStartRequest(loaded: ChatSetup | undefined) {
    const project = props.project?.id;
    const request = project ? takeRequestFor(project) : null;
    if (!request) return;
    if (request.waits) {
      setDraft(request.text);
      return;
    }
    if (loaded?.model) {
      send(request.text);
      return;
    }
    const start = loaded && ownQuestions().find(({ entry }) => entry.takesRequest);
    if (start) askOwn(start, request.text);
    else setDraft(request.text);
  }

  /** A request of the start page waits for this project: the panel opens for it. */
  function hasStartRequest(): boolean {
    const project = props.project?.id;
    return project !== undefined && pendingRequest()?.projectId === project;
  }

  /** The page beside the chat, so a question can be about it. */
  function thisPage(): ChatContext {
    const heading = document.querySelector('#content h1')?.textContent?.trim();
    return { title: heading || document.title, page: location.pathname };
  }

  function onAsk(event: Event) {
    const asked = (event as CustomEvent<Asked>).detail;
    setContext(asked.context);
    if (props.place === 'closed') place(toggled('closed', lastOpen()));
    if (asked.question) send(asked.question);
  }

  onSettled(() => {
    document.addEventListener('keydown', onKey);
    window.addEventListener(ASK_EVENT, onAsk);
    getChatPanel()
      .then(adopt)
      .catch(() => undefined);
    if (hasStartRequest() && props.place === 'closed') place(toggled('closed', lastOpen()));
    return () => {
      document.removeEventListener('keydown', onKey);
      window.removeEventListener(ASK_EVENT, onAsk);
    };
  });

  const docked = () => props.place === 'left' || props.place === 'right';
  /** The chats of this project before: a new chat starts where they are. */
  const earlierEntries = (): MenuEntry[] =>
    conversation.earlier().map((chat) => ({ id: chat.id, label: chat.title, onSelect: () => openEarlier(chat.id) }));
  const ownEntries = (): MenuEntry[] =>
    ownQuestions().map((question) => ({ id: question.entry.id, label: wordsOf(question), onSelect: () => askOwn(question) }));
  const isBegun = () => conversation.messages().length > 0 || own().length > 0;
  /** The list went with the start of the conversation, so its questions stand in a menu from then on. */
  const offersAgain = () => isBegun() && ownQuestions().length > 0;

  function openEarlier(chat: string) {
    setOwn([]);
    void conversation.open(chat);
  }

  function startAgain() {
    setOwn([]);
    conversation.fresh();
  }

  const writing = () => conversation.sending() || isWriting(conversation.messages());
  const noModel = () => setup()?.model === false;
  /** Whether this build has the page where a workspace connects a model. */
  const canConnect = () => frame.features().routes.some(({ entry }) => entry.section === 'providers');

  /** Following a link leaves the chat open beside the page; a chat that hides the page makes way for it. */
  function followed() {
    if (props.place === 'full' || window.matchMedia('(max-width: 1050px)').matches) props.onFollow();
  }

  return (
    <aside
      id={PANEL_ID}
      class={styles.panel}
      data-place={props.place}
      hidden={props.place === 'closed'}
      aria-label={text('chat')}
      data-width={width()}
    >
      <header class={styles.header}>
        <h2 class={styles.title}>{text('chat')}</h2>
        <button
          type="button"
          class={styles.iconButton}
          title={text('newChat')}
          aria-label={text('newChat')}
          onClick={startAgain}
        >
          <Icon name="circle-plus" />
        </button>
        <div class={styles.tools} role="group" aria-label={text('placement')}>
          <For each={placeButtons}>
            {(button) => (
              <button
                type="button"
                class={[styles.iconButton, styles.placeButton]}
                title={text(button.label)}
                aria-label={text(button.label)}
                aria-pressed={props.place === button.place ? 'true' : 'false'}
                onClick={() => place(button.place)}
              >
                <Icon name={button.icon} />
              </button>
            )}
          </For>
          <button
            type="button"
            class={[styles.iconButton, styles.placeButton]}
            title={text('placeFull')}
            aria-label={text('placeFull')}
            aria-pressed={props.place === 'full' ? 'true' : 'false'}
            onClick={() => place(props.place === 'full' ? lastDocked() : 'full')}
          >
            <Icon name="maximize" />
          </button>
          <button
            type="button"
            class={styles.iconButton}
            title={`${text('close')} (${text('shortcut')})`}
            aria-label={text('close')}
            onClick={() => place('closed')}
          >
            <Icon name="x" />
          </button>
        </div>
      </header>

      <div class={styles.body} ref={log}>
        <Show
          when={isBegun()}
          fallback={
            <div class={styles.welcome}>
              <h3 class={styles.welcomeTitle}>{text('welcome')}</h3>
              <p class={styles.note}>{text('welcomeText')}</p>
              <Show when={noModel()}>
                <OwnQuestions questions={ownQuestions()} onAsk={askOwn} />
              </Show>
              <ul class={styles.ideas} aria-label={text('ideas')}>
                <For each={ideas}>
                  {(idea) => (
                    <li>
                      <button type="button" class={styles.idea} disabled={noModel()} onClick={() => send(text(idea))}>
                        {text(idea)}
                      </button>
                    </li>
                  )}
                </For>
              </ul>
              <Show when={!noModel()}>
                <OwnQuestions questions={ownQuestions()} onAsk={askOwn} />
              </Show>
              <Show when={earlierEntries().length > 0}>
                <div class={styles.earlier}>
                  <Menu label={text('earlier')} entries={earlierEntries()} />
                </div>
              </Show>
              <p class={styles.note}>
                <kbd class={styles.key}>{text('keyCtrl')}</kbd> <kbd class={styles.key}>/</kbd> {text('shortcutAfter')}
              </p>
            </div>
          }
        >
          <Messages
            messages={conversation.messages()}
            own={own()}
            project={props.project}
            sending={conversation.sending()}
            onDecide={conversation.decide}
            onFollow={followed}
          />
        </Show>
        <Show when={conversation.problem()}>{(problem) => <p class={styles.failure} role="alert">{problem()}</p>}</Show>
      </div>

      <Show when={offersAgain() || noModel()}>
        <div class={styles.dock}>
          <Show when={offersAgain()}>
            <Menu label={text('ownQuestions')} entries={ownEntries()} />
          </Show>
          <Show when={noModel()}>
            <p class={styles.setup} role="status">
              {text('noModel')}{' '}
              <Show when={canConnect()}>
                <Link class="text-link" href={`${frame.base()}/providers`} onClick={followed}>
                  {text('connectModel')}
                </Link>
              </Show>
            </p>
          </Show>
        </div>
      </Show>
      <Show when={props.visitor}>
        <p class={styles.visitor}>{text('visitorNote')}</p>
      </Show>

      <form
        class={styles.composer}
        onSubmit={(event) => {
          event.preventDefault();
          send(draft());
        }}
      >
        <Show
          when={context()?.title}
          fallback={
            <Show when={docked()}>
              <button type="button" class={['text-button', styles.aboutPage]} onClick={() => setContext(thisPage())}>
                {text('aboutPage')}
              </button>
            </Show>
          }
        >
          {(title) => (
            <p class={styles.context}>
              {text('askedOn', { title: title() })}
              <button type="button" class={styles.iconButton} aria-label={text('dropContext')} onClick={() => setContext(undefined)}>
                <Icon name="x" />
              </button>
            </p>
          )}
        </Show>
        <label class={styles.question}>
          <span class={styles.offscreen}>{text('question')}</span>
          <textarea
            ref={field}
            rows={2}
            value={draft()}
            placeholder={text('placeholder')}
            disabled={noModel()}
            onInput={(event) => setDraft(event.currentTarget.value)}
            onKeyDown={(event) => {
              if (event.key !== 'Enter' || event.shiftKey || event.isComposing) return;
              event.preventDefault();
              send(draft());
            }}
          />
        </label>
        <div class={styles.composerActions}>
          <Show when={canRetry(conversation.messages()) && !writing()}>
            <button type="button" class="text-button" onClick={() => conversation.retry()}>
              {text('retry')}
            </button>
          </Show>
          <Show
            when={writing()}
            fallback={
              <button type="submit" class="primary" disabled={noModel() || draft().trim().length === 0}>
                <Icon name="send" />
                {text('send')}
              </button>
            }
          >
            <button type="button" onClick={() => void conversation.stop()}>
              {text('stop')}
            </button>
          </Show>
        </div>
      </form>

      <Show when={docked()}>
        <Edge
          place={props.place}
          width={width()}
          label={text('width')}
          hint={text('widthHint')}
          controls={PANEL_ID}
          onWidth={resize}
          onPreview={(next) => setWidth(clampWidth(next, window.innerWidth))}
        />
      </Show>
    </aside>
  );
}
