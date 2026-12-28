export interface Project {
  id: string;
  name: string;
  domain: string;
  market: string;
  language: string;
  createdAt: string;
}
export interface Field {
  name: string;
  label: string;
  type: 'text' | 'textarea' | 'number' | 'select';
  required?: boolean;
  options?: string[];
  placeholder?: string;
  step?: 'any';
  min?: number;
  max?: number;
}
export interface Provider {
  enabled?: boolean;
  id: string;
  name: string;
  capabilities: string[];
  configured: boolean;
  operations?: Record<string, { description: string; fields: Field[]; sampleFields?: string[] }>;
}
export interface Observation {
  kind: string;
  label: string;
  value: string | number | null;
  url?: string;
  details?: Record<string, unknown>;
}
export interface Recommendation {
  title: string;
  reason: string;
  evidence: number[];
}
export interface Run {
  id: string;
  series: string;
  projectId: string;
  providerId: string;
  capability: string;
  input: Record<string, unknown>;
  status: 'queued' | 'running' | 'completed' | 'failed';
  createdAt: string;
  completedAt: string | null;
  error: string | null;
  observations: Observation[];
  recommendations: Recommendation[];
  cost: { amount: number; currency: string } | null;
}
export interface Brief {
  id: string;
  projectId: string;
  runId: string;
  title: string;
  createdAt: string;
  recommendations: Recommendation[];
  observations: Observation[];
}
export interface Schedule {
  id: string;
  projectId: string;
  providerId: string;
  capability: string;
  intervalMinutes: number;
  enabled: boolean;
  nextRunAt: string;
  createdAt: string;
}

export const operationNames: Record<string, string> = {
  audit: 'Page audit',
  keywords: 'Keyword research',
  rank: 'Rank tracking',
  'local-grid': 'Local map grid',
  backlinks: 'Backlink profile',
  domain: 'Domain research',
  answers: 'Answer visibility',
  'market-sources': 'Market source domains',
  'market-history': 'Monthly source mentions',
  performance: 'Search performance',
  traffic: 'Site traffic',
  videos: 'Video search'
};
export const operationName = (id: string) => operationNames[id] || id.replaceAll('-', ' ');
export const indexedPlatformNames: Record<string, string> = { google: 'Google AI Overviews', chat_gpt: 'ChatGPT' };
export const isActive = (status: Run['status']) => status === 'queued' || status === 'running';

// The first connected and enabled provider that can run this capability.
export function capableProvider(providers: Provider[], capability: string) {
  const capable = (provider: Provider) => {
    const enabled = provider.enabled !== false;
    const ready = enabled && provider.configured;
    return ready && provider.capabilities.includes(capability);
  };
  return providers.find(capable) ?? null;
}

export function displayTime(value: string | null) {
  if (!value) return '—';
  const time = new Date(value);
  return Number.isNaN(time.getTime())
    ? '—'
    : new Intl.DateTimeFormat(undefined, { dateStyle: 'medium', timeStyle: 'short' }).format(time);
}

export function safeUrl(raw?: string): string | undefined {
  if (!raw) return;
  try {
    const url = new URL(raw);
    if (url.protocol === 'http:' || url.protocol === 'https:') return url.href;
  } catch {
    /* An observation can contain an unlinked source. */
  }
}
