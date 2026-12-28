import { createHash } from 'node:crypto';
import { isIP } from 'node:net';

export type PublicToolKind = 'text' | 'check' | 'site' | 'model' | 'keywords';
type Rule = { perClient: number; windowMs: number; concurrent: number; dailyEnv?: string; dailyDefault?: number };

const minute = 60_000;
export const publicToolRules: Record<PublicToolKind, Rule> = {
  text: { perClient: 120, windowMs: 10 * minute, concurrent: 32 },
  check: { perClient: 30, windowMs: 10 * minute, concurrent: 16 },
  site: { perClient: 3, windowMs: 60 * minute, concurrent: 2 },
  model: { perClient: 10, windowMs: 60 * minute, concurrent: 4, dailyEnv: 'PINLER_PUBLIC_TOOLS_MODEL_DAILY_LIMIT', dailyDefault: 300 },
  keywords: { perClient: 5, windowMs: 60 * minute, concurrent: 2, dailyEnv: 'PINLER_PUBLIC_TOOLS_KEYWORD_DAILY_LIMIT', dailyDefault: 0 },
};

export type Refusal = { status: 429 | 503; retryAfterSeconds: number; message: string };
type Window = { count: number; resetAt: number };

function dailyLimit(rule: Rule): number | null {
  if (!rule.dailyEnv) return null;
  const configured = Number(process.env[rule.dailyEnv]);
  if (Number.isInteger(configured) && configured >= 0) return configured;
  return rule.dailyDefault ?? null;
}

export function dailyLimitOf(kind: PublicToolKind): number | null {
  return dailyLimit(publicToolRules[kind]);
}

function utcDay(now: number): string {
  return new Date(now).toISOString().slice(0, 10);
}

function secondsUntil(time: number, now: number): number {
  return Math.max(1, Math.ceil((time - now) / 1000));
}

function nextUtcMidnight(now: number): number {
  const next = new Date(now);
  next.setUTCHours(24, 0, 0, 0);
  return next.getTime();
}

function groupsOf(part: string | undefined): string[] {
  if (!part) return [];
  return part.split(':');
}

function expandIpv6(address: string): string[] {
  const [left, right] = address.split('::');
  const head = groupsOf(left);
  if (right === undefined) return head;
  const tail = groupsOf(right);
  const missing = Array<string>(8 - head.length - tail.length).fill('0');
  return [...head, ...missing, ...tail];
}

// IPv6 visitors usually hold a whole /64, so it counts as one network.
export function networkOf(address: string): string {
  const plain = address.replace(/^::ffff:/i, '');
  if (isIP(plain) !== 6) return plain;
  return expandIpv6(plain.toLowerCase()).slice(0, 4).join(':') + '::/64';
}

// Counters live in this process only: nothing about a visitor is stored, and the key is a digest.
export function clientKey(kind: 'network' | 'tenant', value: string): string {
  return kind + ':' + createHash('sha256').update(value).digest('base64url').slice(0, 22);
}

function windowText(rule: Rule): string {
  if (rule.windowMs >= 60 * minute) return 'an hour';
  return rule.windowMs / minute + ' minutes';
}

export class PublicToolLimits {
  private readonly windows = new Map<string, Window>();
  private readonly daily = new Map<PublicToolKind, { day: string; count: number }>();
  private readonly running = new Map<PublicToolKind, number>();

  constructor(private readonly rules = publicToolRules, private readonly clock = () => Date.now()) {}

  take(kind: PublicToolKind, client: string): Refusal | null {
    const rule = this.rules[kind];
    const now = this.clock();
    const busy = (this.running.get(kind) ?? 0) >= rule.concurrent;
    if (busy) return { status: 503, retryAfterSeconds: 30, message: 'Pinler is running as many of these checks as it can right now. Try again in a minute.' };
    const window = this.windowFor(kind + '|' + client, rule, now);
    if (window.count >= rule.perClient)
      return { status: 429, retryAfterSeconds: secondsUntil(window.resetAt, now), message: 'You have run ' + rule.perClient + ' of these checks in ' + windowText(rule) + '.' };
    const limit = dailyLimit(rule);
    const today = this.dailyFor(kind, now);
    if (limit !== null && today.count >= limit)
      return { status: 429, retryAfterSeconds: secondsUntil(nextUtcMidnight(now), now), message: 'This tool reached its daily limit on this installation. Try again tomorrow.' };
    window.count++;
    today.count++;
    this.running.set(kind, (this.running.get(kind) ?? 0) + 1);
    return null;
  }

  release(kind: PublicToolKind) {
    this.running.set(kind, Math.max(0, (this.running.get(kind) ?? 0) - 1));
  }

  private windowFor(key: string, rule: Rule, now: number): Window {
    const current = this.windows.get(key);
    if (current && current.resetAt > now) return current;
    if (this.windows.size > 20_000) this.prune(now);
    const fresh = { count: 0, resetAt: now + rule.windowMs };
    this.windows.set(key, fresh);
    return fresh;
  }

  private dailyFor(kind: PublicToolKind, now: number) {
    const day = utcDay(now);
    const current = this.daily.get(kind);
    if (current && current.day === day) return current;
    const fresh = { day, count: 0 };
    this.daily.set(kind, fresh);
    return fresh;
  }

  private prune(now: number) {
    for (const [key, window] of this.windows) {
      if (window.resetAt <= now) this.windows.delete(key);
    }
  }
}
