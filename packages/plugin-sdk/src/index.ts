export type { ResearchAlertEvent, ResearchAlertSink, ResearchAlertTrigger } from './alerts.js';
export * from './reports.js';
export type { WriterMessage, WriterPlugin, WriterReply, WriterRequest } from './writers.js';
export interface RankEvidence {
  runId: string;
  observedAt: string;
  dateSource: 'supplier' | 'run';
  index: number;
  returned: number | null;
  status: 'ranked' | 'found-without-position' | 'outside-observed' | 'empty-results' | 'partial-results' | 'unknown';
}

export type Input = Record<string, unknown>;
export const maxAuditPages = 50;
export interface Context {
  domain: string;
  market: string;
  language: string;
  tenantId?: string;
  credentials?: Record<string, string>;
}
export type AccountContext = Pick<Context, 'tenantId' | 'credentials'>;
export type ProjectScope = Pick<Context, 'domain' | 'market' | 'language'>;
export interface CredentialField {
  name: string;
  label: string;
  secret: boolean;
  required?: boolean;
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
export interface Operation {
  metered?: boolean;
  metering?: 'per-call';
  sampleFields?: string[];
  description: string;
  fields: Field[];
}
export interface Observation {
  kind: string;
  label: string;
  value: string | number | null;
  url?: string;
  details?: Record<string, unknown>;
}
export interface Recommendation {
  priority?: 'high' | 'medium' | 'low';
  title: string;
  reason: string;
  evidence: number[];
}
export interface Result {
  observations: Observation[];
  recommendations: Recommendation[];
  cost?: { amount: number; currency: string };
}
export interface ResearchPlugin {
  version: 1;
  id: string;
  name: string;
  operations: Record<string, Operation>;
  credentialFields?: CredentialField[];
  configured(context: AccountContext): boolean;
  validateInput?(capability: string, input: Input): void;
  planMeteredCalls?(capability: string, input: Input, project?: ProjectScope): number;
  run(capability: string, input: Input, context: Context): Promise<Result>;
}
export interface PageSample {
  html: string;
  url: string;
  method: 'snapshot' | 'http';
  context: Context;
}
export interface RuleFinding {
  observation: Observation;
  action?: Omit<Recommendation, 'evidence'>;
}
export interface PageRule {
  version: 1;
  id: string;
  /** Run only when this ID is selected in the site audit's optional page rule field. */
  optIn?: boolean;
  inspect(page: PageSample): RuleFinding[] | Promise<RuleFinding[]>;
}
export interface RecommendationRule {
  version: 1;
  id: string;
  evaluate(result: Readonly<Result>, context: Context): Recommendation[] | Promise<Recommendation[]>;
}

export interface ResearchPack {
  schemaVersion: 1;
  id: string;
  revision: number;
  name: string;
  description: string;
  category: 'industry' | 'locale';
  market?: string;
  language?: string;
  checks: {
    id: string;
    name: string;
    kind: 'keyword' | 'prompt' | 'page' | 'domain' | 'custom';
    providerId: string;
    capability: string;
    input: Record<string, string | number>;
  }[];
}
