// SPDX-License-Identifier: Apache-2.0
/** "Ask about this": a page hands what the person looks at to the chat, which opens with it. */
import type { ChatContext } from '@ever-pinler/runtime-api-client/api';

/** The event the chat listens for. */
export const ASK_EVENT = 'pinler:ask';

/** What a page hands to the chat. */
export interface Asked {
  context: ChatContext;
  /** A question to send at once; without it the chat opens with the context, and the person writes. */
  question?: string;
}

/** Hands what the person looks at to the chat, which opens. */
export function askAbout(asked: Asked) {
  window.dispatchEvent(new CustomEvent<Asked>(ASK_EVENT, { detail: asked }));
}
