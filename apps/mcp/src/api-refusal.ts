const reasonLimit = 500;

function isSentence(part: unknown): part is string {
  return typeof part === 'string' && part.trim() !== '';
}

function messageOf(text: string): unknown {
  try {
    const parsed: unknown = JSON.parse(text);
    if (!parsed || typeof parsed !== 'object') return null;
    return (parsed as { message?: unknown }).message;
  } catch {
    return null;
  }
}

// The API writes its refusals for the person who made the call, so the agent relaying it can act on them.
export function apiReason(text: string): string | null {
  const message = messageOf(text);
  let parts: unknown[] = [message];
  if (Array.isArray(message)) parts = message;
  const sentences = parts.filter(isSentence).map((part) => part.trim());
  if (sentences.length === 0) return null;
  return sentences.join(' ').slice(0, reasonLimit);
}

export function apiRefusal(status: number, text: string): string {
  const returned = 'Research API returned HTTP ' + status;
  const reason = apiReason(text);
  if (reason) return returned + ': ' + reason;
  return returned + '. Check the project, input and access.';
}
