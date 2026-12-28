import Anthropic from '@anthropic-ai/sdk';
import type { AccountContext, WriterPlugin, WriterRequest } from '@ever-pinler/plugin-sdk';
import { credential } from './contracts.js';

export const defaultClaudeModel = 'claude-opus-5-5';

function apiKey(context: AccountContext) {
  return credential(context, 'apiKey', 'ANTHROPIC_API_KEY');
}

function model(context: AccountContext) {
  const chosen = credential(context, 'model', 'ANTHROPIC_MODEL')?.trim();
  if (chosen) return chosen;
  return defaultClaudeModel;
}

function plainError(error: unknown): Error {
  if (error instanceof Anthropic.AuthenticationError || error instanceof Anthropic.PermissionDeniedError) {
    return new Error('Claude refused the API key. Check the key in the writing model settings.');
  }
  if (error instanceof Anthropic.NotFoundError) {
    return new Error('Claude does not know this model. Check the model name in the writing model settings.');
  }
  if (error instanceof Anthropic.RateLimitError) {
    return new Error('Claude is over its rate limit for this key. Try again in a few minutes.');
  }
  if (error instanceof Anthropic.APIUserAbortError || error instanceof Anthropic.APIConnectionTimeoutError) {
    return new Error('Claude took too long to write this article. Try again.');
  }
  if (error instanceof Anthropic.APIConnectionError) {
    return new Error('Pinler could not reach Claude. Try again in a few minutes.');
  }
  if (error instanceof Anthropic.BadRequestError) {
    return new Error('Claude rejected the request. Check the model name in the writing model settings.');
  }
  if (error instanceof Anthropic.APIError) {
    return new Error('Claude could not write this article right now. Try again later.');
  }
  if (error instanceof Error) return error;
  return new Error('Claude could not write this article.');
}

async function complete(request: WriterRequest, context: AccountContext) {
  const client = new Anthropic({ apiKey: apiKey(context), maxRetries: 2, timeout: 10 * 60_000 });
  const system = request.messages.filter(message => message.role === 'system').map(message => message.content).join('\n\n');
  const messages = request.messages.filter(message => message.role === 'user')
    .map(message => ({ role: 'user' as const, content: message.content }));
  let reply: Anthropic.Message;
  try {
    // Streaming keeps a long article from hitting the request timeout.
    const stream = client.messages.stream({
      model: model(context),
      max_tokens: request.maxTokens,
      system,
      messages,
      thinking: { type: 'adaptive' },
      output_config: { format: { type: 'json_schema', schema: request.schema } },
    }, { signal: request.signal });
    reply = await stream.finalMessage();
  } catch (error) {
    throw plainError(error);
  }
  if (reply.stop_reason === 'refusal') throw new Error('Claude declined to write this article.');
  if (reply.stop_reason === 'max_tokens') throw new Error('Claude ran out of room before finishing the article.');
  const text = reply.content.flatMap(block => {
    if (block.type === 'text') return [block.text];
    return [];
  }).join('');
  return { text, model: reply.model, inputTokens: reply.usage.input_tokens, outputTokens: reply.usage.output_tokens };
}

export const claudeWriter: WriterPlugin = {
  version: 1,
  id: 'claude',
  name: 'Claude',
  credentialFields: [
    { name: 'apiKey', label: 'API key', secret: true, required: true },
    { name: 'model', label: 'Model, ' + defaultClaudeModel + ' when empty', secret: false },
  ],
  configured: context => Boolean(apiKey(context)),
  complete,
};
