// SPDX-License-Identifier: Apache-2.0
/** One conversation of the panel: its messages as the stream writes them, and what a person can do with it. */
import { ApiError } from '@ever-pinler/runtime-api-client';
import {
  type ChatContext,
  type ChatMessage,
  type ChatSummary,
  createChat,
  getChat,
  listChats,
  stopChat,
} from '@ever-pinler/runtime-api-client/api';
import { createSignal } from 'solid-js';
import { answerChatStep, askChat, type ChatFrame } from '@ever-pinler/runtime-api-client/chat';
import { applied } from './conversation.ts';
import { text } from './texts/texts.ts';

function sentenceOf(cause: unknown): string {
  if (cause instanceof ApiError && cause.message) return cause.message;
  return text('sendFailed');
}

export function createConversation(projectId: () => string | undefined) {
  const [id, setId] = createSignal<string>();
  const [title, setTitle] = createSignal<string>();
  const [messages, setMessages] = createSignal<readonly ChatMessage[]>([]);
  const [sending, setSending] = createSignal(false);
  const [problem, setProblem] = createSignal<string>();
  const [earlier, setEarlier] = createSignal<readonly ChatSummary[]>([]);

  async function begun(): Promise<string> {
    const known = id();
    if (known) return known;
    const made = await createChat({ body: { projectId: projectId() } });
    setId(made.id);
    setTitle(undefined);
    return made.id;
  }

  function onFrame(frame: ChatFrame) {
    if (frame.kind === 'error') setProblem(frame.message);
    else setMessages((now) => applied(now, frame));
  }

  /** Sends to an operation that answers with the stream, and applies each frame. */
  async function streamTo(send: (chat: string) => Promise<void>) {
    setSending(true);
    setProblem(undefined);
    try {
      await send(await begun());
    } catch (cause) {
      setProblem(sentenceOf(cause));
    } finally {
      setSending(false);
    }
  }

  function ask(question: string, context?: ChatContext) {
    const trimmed = question.trim();
    if (!trimmed || sending()) return;
    if (messages().length === 0) setTitle(trimmed.split('\n')[0]);
    void streamTo((chat) => askChat(chat, { text: trimmed, context }, onFrame));
  }

  function retry() {
    setMessages((now) => now.slice(0, -1));
    void streamTo((chat) => askChat(chat, { retry: true }, onFrame));
  }

  function decide(step: string, run: boolean) {
    void streamTo((chat) => answerChatStep(chat, step, run, onFrame));
  }

  async function stop() {
    const chat = id();
    if (chat) await stopChat({ path: { id: chat } }).catch((cause: unknown) => setProblem(sentenceOf(cause)));
  }

  async function open(chat: string) {
    setProblem(undefined);
    try {
      const read = await getChat({ path: { id: chat } });
      setId(read.id);
      setTitle(read.title);
      setMessages(read.messages);
    } catch (cause) {
      setProblem(sentenceOf(cause));
    }
  }

  /** A new chat; the one before joins the earlier chats. */
  function fresh() {
    setId(undefined);
    setTitle(undefined);
    setMessages([]);
    setProblem(undefined);
    void readEarlier();
  }

  async function readEarlier() {
    try {
      setEarlier(await listChats({ query: { limit: 20 } }));
    } catch (cause) {
      setProblem(sentenceOf(cause));
    }
  }

  return { id, title, messages, sending, problem, earlier, ask, retry, decide, stop, open, fresh, readEarlier };
}

export type Conversation = ReturnType<typeof createConversation>;
