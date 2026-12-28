'use client';
export class ApiError extends Error {
  constructor(
    message: string,
    readonly status: number
  ) {
    super(message);
  }
}

export async function request<T>(
  path: string,
  method = 'GET',
  body?: unknown,
  idempotencyKey?: string,
  signal?: AbortSignal
): Promise<T> {
  const headers: Record<string, string> = { 'Content-Type': 'application/json' };
  if (idempotencyKey) headers['Idempotency-Key'] = idempotencyKey;
  const response = await fetch(path, {
    method,
    headers,
    credentials: 'same-origin',
    cache: 'no-store',
    signal,
    body: body === undefined ? undefined : JSON.stringify(body)
  });
  const value = await response.json().catch(() => null);
  if (!response.ok) {
    const detail = value?.message ?? value?.detail;
    throw new ApiError(
      typeof detail === 'string'
        ? detail
        : Array.isArray(detail)
          ? detail.join('. ')
          : 'This request could not be completed.',
      response.status
    );
  }
  return value as T;
}
export async function collectPages<T>(path: string, signal?: AbortSignal): Promise<T[]> {
  const items: T[] = [];
  const separator = path.includes('?') ? '&' : '?';
  const size = 100;
  for (let offset = 0; ; offset += size) {
    const page = await research<T[]>(
      path + separator + 'limit=' + size + '&offset=' + offset,
      'GET',
      undefined,
      undefined,
      signal
    );
    items.push(...page);
    if (page.length < size) return items;
  }
}
export function research<T>(path: string, method = 'GET', body?: unknown, key?: string, signal?: AbortSignal) {
  return request<T>('/api/research/' + path, method, body, key, signal);
}
