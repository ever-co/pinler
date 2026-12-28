import type { AccountContext, CredentialField } from './index.js';

export interface WriterMessage {
  role: 'system' | 'user';
  content: string;
}
export interface WriterRequest {
  messages: WriterMessage[];
  maxTokens: number;
  /** JSON Schema of the one object the answer must be. Every object in it sets additionalProperties to false. */
  schema: Record<string, unknown>;
  signal?: AbortSignal;
}
export interface WriterReply {
  text: string;
  model?: string;
  inputTokens?: number;
  outputTokens?: number;
}
/** A language model service a workspace connects with its own key to write articles. */
export interface WriterPlugin {
  version: 1;
  id: string;
  name: string;
  credentialFields: CredentialField[];
  configured(context: AccountContext): boolean;
  complete(request: WriterRequest, context: AccountContext): Promise<WriterReply>;
}
